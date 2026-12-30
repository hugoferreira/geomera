use geomera::{Boundary, Geometry, PathEdge, SolveStatus, parse, render_dxf, render_svg, solve};
use rstest::rstest;
use std::f64::consts::{FRAC_PI_2, PI, SQRT_2, TAU};

fn sector(sweep: i32, hole: (i32, i32)) -> (Geometry, Vec<&'static str>) {
    let (x, y) = hole;
    let source = format!(
        "sketch sector
    point A, B
    construction point O
    line Chord = A -- B
    arc Rim = A --- B around O
    circle Hole
    constrain
        A = (10, 0)
        B = (0, 10)
        O = origin
        Rim.sweep = {sweep}
        Hole = ({x}, {y}) radius 1
"
    );
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    (
        report.geometry.unwrap(),
        report
            .diagnostics
            .iter()
            .filter(|entry| entry.line.is_none())
            .map(|entry| entry.code)
            .collect(),
    )
}

#[rstest]
#[case::minor(-90, (6, 6), [0.0, 0.0], "0 0")]
#[case::major(270, (0, 0), [-10.0, -10.0], "1 1")]
fn two_edge_profiles_nest_holes_on_the_selected_sweep(
    #[case] sweep: i32,
    #[case] hole: (i32, i32),
    #[case] minimum: [f64; 2],
    #[case] flags: &str,
) {
    let (geometry, diagnostics) = sector(sweep, hole);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let [profile] = geometry.profiles.as_slice() else {
        panic!("expected one profile, got {:?}", geometry.profiles);
    };
    let Boundary::Path { edges } = &profile.boundary else {
        panic!("expected a mixed boundary");
    };
    assert_eq!(
        edges,
        &[
            PathEdge::Line {
                line: 0,
                reversed: false
            },
            PathEdge::Arc {
                arc: 0,
                reversed: true
            },
        ]
    );
    assert!(matches!(
        profile.holes.as_slice(),
        [Boundary::Circle { circle: 0 }]
    ));
    let bounds = geomera::view_bounds(&geometry);
    assert!((bounds.min.x - minimum[0]).abs() < 1e-6);
    assert!((bounds.min.y - minimum[1]).abs() < 1e-6);
    let svg = render_svg(&geometry);
    let (_, arc) = svg.split_once("<path id=\"Rim\"").unwrap();
    assert!(arc.contains(&format!(" 0 {flags} ")), "{arc}");
    assert!(arc.contains("stroke-dasharray"));
    let dxf = render_dxf(&geometry);
    assert!(dxf.contains("\n0\nARC\n100\nAcDbEntity\n8\nSKETCH\n6\nDASHED\n"));
}

#[test]
fn an_outside_circle_touches_only_the_major_arc() {
    let (major, diagnostics) = sector(270, (-11, 0));
    assert!(major.profiles.is_empty());
    assert!(diagnostics.contains(&"intersecting_profiles"));
    let (minor, diagnostics) = sector(-90, (-11, 0));
    assert_eq!(minor.profiles.len(), 2);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}

#[rstest]
#[case::minor(-90, (6, 6), FRAC_PI_2)]
#[case::major(270, (0, 0), 3.0 * FRAC_PI_2)]
fn mixed_profile_measurements_respect_the_selected_arc_sweep(
    #[case] sweep: i32,
    #[case] hole: (i32, i32),
    #[case] radians: f64,
) {
    let (geometry, diagnostics) = sector(sweep, hole);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let [profile] = geometry.profiles.as_slice() else {
        panic!("expected a single profile");
    };
    let area = 50.0 * (radians - radians.sin()) - PI;
    let perimeter = 10.0 * (SQRT_2 + radians) + TAU;
    assert!((profile.area(&geometry) - area).abs() < 1e-8);
    assert!((profile.perimeter(&geometry) - perimeter).abs() < 1e-8);
}

#[test]
fn profile_measurements_include_only_immediate_holes() {
    let source = "sketch ring_and_island
    circle Outer, Hole, Island
    constrain
        Outer = (0, 0) radius 10
        Hole = (0, 0) radius 6
        Island = (0, 0) radius 2";
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    let geometry = report.geometry.unwrap();
    let [ring, island] = geometry.profiles.as_slice() else {
        panic!("expected a ring and a separate nested island");
    };
    assert!((ring.area(&geometry) - 64.0 * PI).abs() < 1e-8);
    assert!((ring.perimeter(&geometry) - 16.0 * TAU).abs() < 1e-8);
    assert!((island.area(&geometry) - 4.0 * PI).abs() < 1e-8);
    assert!((island.perimeter(&geometry) - 2.0 * TAU).abs() < 1e-8);
}

#[test]
fn linear_profile_measurements_work_far_from_the_origin() {
    let source = "sketch rectangle
    point A, B, C, D
    line AB = B -- A
    line BC = B -- C
    line CD = D -- C
    line DA = D -- A
    constrain
        A = (1000000, 2000000)
        B = (1000010, 2000000)
        C = (1000010, 2000008)
        D = (1000000, 2000008)";
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    let geometry = report.geometry.unwrap();
    let [profile] = geometry.profiles.as_slice() else {
        panic!("expected a rectangle");
    };
    assert!((profile.area(&geometry) - 80.0).abs() < 1e-8);
    assert!((profile.perimeter(&geometry) - 36.0).abs() < 1e-8);
}
