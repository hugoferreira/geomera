use geomera::{Boundary, Geometry, PathEdge, SolveStatus, parse, render_dxf, render_svg, solve};
use rstest::rstest;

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
        fix Hole = ({x}, {y}) radius 1
"
    );
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    (
        report.geometry.unwrap(),
        report
            .diagnostics
            .iter()
            .filter(|entry| entry.code != "redundant")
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
