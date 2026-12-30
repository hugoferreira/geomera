use geomera::{
    BRACKET, Bounds, DimensionId, DimensionViewport, Geometry, Position, SolveStatus, SourceEntity,
    dimension_drawings, parse, parse_with_source_map, preview_dimension_drawings, render_dxf,
    render_svg, solve,
};
use rstest::rstest;

fn geometry(source: &str) -> Geometry {
    let result = solve(&parse(source).unwrap());
    assert_eq!(result.status, SolveStatus::Solved);
    result.geometry.unwrap()
}

#[rstest]
#[case("", 0)]
#[case("    render\n        dimensions on\n", 5)]
#[case("    render\n        dimension length AB\n", 1)]
#[case("    render\n        dimensions on\n        dimension length AB\n", 1)]
#[case("    render\n        dimensions off\n        dimension length AB\n", 0)]
#[case("    render\n        dimension length AB\n        dimensions off\n", 0)]
#[case(
    "    render\n        dimensions off\n        dimension length AB\n        dimensions on\n",
    1
)]
fn rows_select_dimensions_and_the_toggle_controls_visibility(
    #[case] render: &str,
    #[case] count: usize,
) {
    let source = BRACKET.split("    render").next().unwrap();
    let source = format!("{source}{render}");
    let result = solve(&parse(&source).unwrap());
    let geometry = result.geometry.unwrap();
    assert_eq!(result.degrees_of_freedom, Some(0));
    assert_eq!(result.alternatives.len(), 3);
    assert_eq!(
        dimension_drawings(&geometry, 1.0, |_| (4.0, 1.0)).len(),
        count
    );
    assert_eq!(
        geometry.dimension_annotations.len(),
        usize::from(render.contains("dimension length"))
    );
}

#[test]
fn explicit_dimensions_resolve_forward_and_keyword_named_operands() {
    let source = "sketch placements
    render
        dimension length above above
        dimension distance left B along x_axis below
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
    let geometry = geometry(source);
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
        "dimension length Cap",
        "dimension H.radius above",
        "dimension distance A",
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
        dimension distance A B along Axis
";
    let geometry = geometry(source);
    let drawings = dimension_drawings(&geometry, 1.0, |_| (4.0, 1.0));
    assert_eq!(drawings[0].label, "0 mm");
}

#[test]
fn contact_annotations_respect_the_selected_arc_branch_and_explicit_support() {
    let source = "sketch contact
    point A, B, O, L, R, P
    arc Cap = A -- B around O
    line Edge = L -- R
    constrain
        Cap = (4, 0) -- (0, 4) around (0, 0)
        Edge = (-5, 0) -- (5, 0)
        P = (-4, 0)
";
    let baseline = solve(&parse(source).unwrap());
    let source = format!(
        "{source}    render\n        dimension angle Edge Cap at P\n        dimension angle Edge Cap.support at P"
    );
    let result = solve(&parse(&source).unwrap());
    assert_eq!(result.degrees_of_freedom, baseline.degrees_of_freedom);
    assert_eq!(result.alternatives.len(), 1);
    assert_eq!(result.alternatives.len(), baseline.alternatives.len());
    for geometry in result.geometry.iter().chain(&result.alternatives) {
        let clockwise = geometry.arcs[0].sweep < 0.0;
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
        angle Edge H at at = -90
    render
        dimension angle Edge H at at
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
        dimension angle Edge x_axis at P
        dimension angle Edge.support x_axis at P
";
    let geometry = geometry(source);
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
        dimension angle Tiny y_axis at P
        dimension angle Tiny y_axis at A
";
    let geometry = geometry(source);
    let drawings = dimension_drawings(&geometry, 1e-9, |_| (5e-9, 1e-9));
    assert_eq!(drawings.len(), 1);
    assert_eq!(drawings[0].id, DimensionId::Annotation(9));
}

#[test]
fn labels_distinguish_reference_measurements_and_unmet_targets() {
    let geometry = geometry(include_str!("../examples/dimension-targets.geom"));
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
        .replace("prefer Joint.y = 18", "prefer angle Base = angle LeftArm")
        .replace(
            "dimension length Base\n        dimension length LeftArm",
            "dimension angle Base",
        );
    let report = solve(&parse(&source).unwrap());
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
        length Edge = 12
        distance A B along x_axis = 0
    render
        dimension distance A B along x_axis
";
    let geometry = geometry(source);
    let drawing = &dimension_drawings(&geometry, 0.4, |_| (2.0, 0.4))[0];
    assert_eq!(drawing.label, "0 mm");
    assert_eq!(
        drawing.label_description().as_deref(),
        Some("Driving dimension · 0 mm")
    );
}
