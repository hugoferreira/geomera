use geomera::{BRACKET, Geometry, SolveStatus, dimension_drawings, parse, solve};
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
        fix H = (4, 8) radius 2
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
        fix Axis = (1, 0) -- (0, 0)
    render
        dimension distance A B along Axis
";
    let geometry = geometry(source);
    let drawings = dimension_drawings(&geometry, 1.0, |_| (4.0, 1.0));
    assert_eq!(drawings[0].label, "0 mm");
}
