use geomera::{LineStyle, SolveStatus, parse, render_svg, solve};
use proptest::prelude::*;
use rstest::rstest;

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
#[case::compact("2*length radius+5", 13.0)]
#[case::spaced("2 * length radius + 5", 13.0)]
#[case::mixed("2*length radius -1e-3", 7.999)]
#[case::scientific("2e+0*length radius-1e-3", 7.999)]
#[case::signed_offset("2*length radius- -1e-3", 8.001)]
#[case::compact_signed_offset("2*length radius--1e-3", 8.001)]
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
        angle Measured=0
        length Measured={target}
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

        let supporting = solve(&parse(&format!("{source}        on P supporting AB\n")).unwrap());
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
        fix H = (4, 3) radius 1
    render
        dimensions on
";
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    insta::assert_snapshot!(render_svg(&report.geometry.unwrap()));
}
