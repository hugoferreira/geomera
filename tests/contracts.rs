use geomera::{Grid, GridShape, LineStyle, Position, SolveStatus, parse, render_svg, solve};
use proptest::prelude::*;
use rstest::rstest;

#[rstest]
#[case("point A, origin", "origin")]
#[case("construction circle X", "X")]
#[case("line Y = A -- B", "Y")]
#[case("arc origin = A -- B around C", "origin")]
fn entities_cannot_shadow_builtin_references(#[case] declaration: &str, #[case] name: &str) {
    let error = parse(&format!("sketch origin\n    {declaration}")).unwrap_err();
    assert_eq!(error.line, Some(2));
    assert_eq!(
        error.message,
        format!("'{name}' is a built-in sketch reference. Choose another entity name.")
    );
}

#[rstest]
#[case("sketch X", 1, "sketch")]
#[case("sketch axes\n    param X = 10", 2, "parameter")]
#[case("sketch axes\n    reference Y = Edge.length", 2, "reference")]
fn axis_words_are_reserved_as_names(#[case] source: &str, #[case] line: usize, #[case] kind: &str) {
    let error = parse(source).unwrap_err();
    assert_eq!(error.line, Some(line));
    assert!(error.message.contains("built-in sketch reference"));
    assert!(error.message.ends_with(&format!("another {kind} name.")));
}

#[test]
fn legacy_axis_spellings_are_ordinary_names() {
    let source = "sketch axes\n    point x_axis, y_axis\n    constrain\n        on x_axis X\n        on y_axis Y";
    assert!(parse(source).is_ok());
    assert!(parse(&source.replace("on x_axis X", "on x_axis x_axis")).is_err());
}

#[test]
fn builtin_references_work_with_contextual_and_mixed_case_names() {
    let sketch = parse(
        "sketch origin\n    point Origin, parallel\n    constrain\n        Origin = origin\n        on parallel Y\n        distance(parallel, origin) = 10\n",
    )
    .unwrap();
    let report = solve(&sketch);
    assert_eq!(report.status, SolveStatus::Solved);
    let geometry = report.geometry.unwrap();
    assert_eq!(geometry.points[0].position, Position { x: 0.0, y: 0.0 });
    let position = geometry.points[1].position;
    assert!(position.x.abs() < 1e-6);
    assert!((position.y.abs() - 10.0).abs() < 1e-6);
}

#[rstest]
#[case("grid 0.125", GridShape::Square)]
#[case("grid .125 square", GridShape::Square)]
#[case("grid 1.25e-1 triangular", GridShape::Triangular)]
#[case("grid +.125 hexagonal", GridShape::Hexagonal)]
fn declared_grid_is_order_independent_and_does_not_constrain_coordinates(
    #[case] declaration: &str,
    #[case] shape: GridShape,
) {
    let body = "point grid, triangular\n    constrain\n        grid = origin\n        triangular = (0.3, -0.531)";
    let expected = Grid::new(shape, 0.125);
    let early = parse(&format!(
        "sketch lattice\n    {declaration}\n    units cm\n    {body}"
    ))
    .unwrap();
    let late = parse(&format!(
        "sketch lattice\n    units cm\n    {body}\n    {declaration}"
    ))
    .unwrap();
    assert_eq!(early.grid(), expected);
    assert_eq!(late.grid(), expected);
    let report = solve(&late);
    assert_eq!(report.status, SolveStatus::Solved);
    let geometry = report.geometry.unwrap();
    assert_eq!(geometry.grid, expected);
    let point = geometry.points[1].position;
    assert!((point.x - 0.3).abs() < 1e-9 && (point.y + 0.531).abs() < 1e-9);
    assert!(
        geometry
            .grid
            .unwrap()
            .nearest(point, [false, false])
            .is_none()
    );
    assert_eq!(geometry.points[0].position, Position { x: 0.0, y: 0.0 });
}

#[rstest]
#[case("grid", 2)]
#[case("grid 1e-7", 2)]
#[case("grid -5 square", 2)]
#[case("grid 0", 2)]
#[case("grid NaN", 2)]
#[case("grid 1e10", 2)]
#[case("grid 5 Hexagonal", 2)]
#[case("grid 5 circular", 2)]
#[case("grid 5 triangular extra", 2)]
#[case("grid 5\n    grid 8", 3)]
#[case("render\n        grid 5", 3)]
fn invalid_grid_declarations_report_the_offending_line(#[case] body: &str, #[case] line: usize) {
    let error = parse(&format!("sketch lattice\n    {body}")).unwrap_err();
    assert_eq!(error.line, Some(line));
}

#[rstest]
#[case("+2", 10.0)]
#[case("-2", 6.0)]
fn a_line_named_grid_allows_compact_arithmetic(#[case] offset: &str, #[case] expected: f64) {
    let source = format!(
        "sketch operands
    point A, B, C, D
    line grid = A -- B
    line Target = C -- D
    constrain
        grid = (0, 0) -- (8, 0)
        Target.length = grid.length{offset}"
    );
    let report = solve(&parse(&source).unwrap());
    let geometry = report.geometry.unwrap();
    let [start, end] = [2, 3].map(|point| geometry.points[point].position);
    assert!(((end.x - start.x).hypot(end.y - start.y) - expected).abs() < 1e-6);
}

#[rstest]
#[case::compact("A--B", LineStyle::Default, false)]
#[case::spaced("A -- B", LineStyle::Default, false)]
#[case::dashed("A---B", LineStyle::Dashed, false)]
#[case::dashed_construction("A --- B", LineStyle::Dashed, true)]
fn line_declarations_keep_style_and_construction_independent(
    #[case] endpoints: &str,
    #[case] style: LineStyle,
    #[case] construction: bool,
) {
    let prefix = if construction { "construction " } else { "" };
    let source = format!(
        "sketch beam
    point A, B
    {prefix}line AB = {endpoints}
    constrain
        A = origin
        B = (8, 0)
"
    );
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    let geometry = report.geometry.unwrap();
    let line = &geometry.lines[0];
    assert_eq!(line.style, style);
    assert_eq!(line.construction, construction);
    assert_eq!((line.start, line.end), (0, 1));
}

#[rstest]
#[case::compact("2*radius.length+5", 13.0)]
#[case::spaced("2 * radius.length + 5", 13.0)]
#[case::mixed("2*radius.length -1e-3", 7.999)]
#[case::scientific("2e+0*radius.length-1e-3", 7.999)]
#[case::signed_offset("2*radius.length- -1e-3", 8.001)]
#[case::compact_signed_offset("2*radius.length--1e-3", 8.001)]
fn dimension_arithmetic_accepts_compact_and_spaced_operators(
    #[case] target: &str,
    #[case] length: f64,
) {
    let source = format!(
        "sketch arithmetic
    point A, B, C
    line radius = A--B
    line Measured = B---C
    constrain
        A = (+1e-2,-2)
        B = (4.01,-2)
        angle(X, Measured)=0
        Measured.length={target}
"
    );
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    let geometry = report.geometry.unwrap();
    assert!((geometry.points[2].position.x - (4.01 + length)).abs() < 1e-6);
    assert_eq!(geometry.lines[1].style, LineStyle::Dashed);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn segment_incidence_respects_endpoints(
        x in -40..=40i32,
        y in -40..=40i32,
        dx in 1..=15i32,
        dy in -15..=15i32,
        step in -2..=6i32,
        reverse in any::<bool>(),
    ) {
        let (bx, by) = (x + 4 * dx, y + 4 * dy);
        let (px, py) = (x + step * dx, y + step * dy);
        let endpoints = if reverse { "B -- A" } else { "A -- B" };
        let source = format!(
            "sketch incidence
    point A, B, P
    line AB = {endpoints}
    constrain
        A = ({x}, {y})
        B = ({bx}, {by})
        P = ({px}, {py})
"
        );

        let bounded = solve(&parse(&format!("{source}        on P AB\n")).unwrap());
        prop_assert_eq!(bounded.status.is_feasible(), (0..=4).contains(&step));

        let supporting = solve(&parse(&format!("{source}        on P AB.support\n")).unwrap());
        prop_assert_eq!(supporting.status, SolveStatus::Solved);
    }
}

#[test]
fn dimensioned_svg_preserves_style_visibility_and_coordinates() {
    let source = r"sketch drawing
    units cm
    point A, B
    construction point O
    line AB = A --- B
    construction line Centerline = A -- O
    circle H
    constrain
        A = (0, 0)
        B = (8, 0)
        O = (4, 3)
        H = (4, 3) radius 1
    render
        dimensions on
";
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    insta::assert_snapshot!(render_svg(&report.geometry.unwrap()));
}
