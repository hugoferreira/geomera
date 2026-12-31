use geomera::{
    CurveShape, PreviewSolver, SolveStatus, SourceEntity, parse, parse_with_source_map, solve,
};
use rstest::rstest;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, SQRT_2};

const TRIM: &str = include_str!("../examples/elliptic-trim.geom");
const BORE: &str = include_str!("../examples/oblique-bore.geom");

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

#[test]
fn names_and_drives_semiaxes_with_derived_focus_points() {
    let source = BORE
        .replace("point O, A, B", "point O, A, B, F, G")
        .replace("Bore.minor = 2", "Bore.minor = 0.5 * Bore.major")
        .replace(
            "Hole.radius = 1",
            "Hole.radius = 1\n        F = Bore.focus1\n        G = Bore.focus2",
        );
    let (sketch, map) = parse_with_source_map(&source).unwrap();
    assert!(map.declaration(SourceEntity::Curve(0)).is_some());
    let report = solve(&sketch);
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    let geometry = report.geometry.unwrap();
    let CurveShape::Ellipse { major, minor, .. } = geometry.curves[0].shape else {
        panic!("expected ellipse")
    };
    near(major.x, 4.0);
    near(minor.y, 2.0);
    near(geometry.points[3].position.x, 12.0_f64.sqrt());
    near(geometry.points[4].position.x, -12.0_f64.sqrt());
}

#[test]
fn an_open_sweep_preserves_both_trims_and_their_profiles() {
    let source = TRIM.replace("        Rim.sweep = -90\n", "");
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    let mut sweeps: Vec<_> = report
        .geometry
        .iter()
        .chain(&report.alternatives)
        .map(|geometry| {
            assert_eq!(geometry.profiles.len(), 1);
            let CurveShape::Ellipse { sweep, .. } = geometry.curves[1].shape else {
                panic!("expected trim")
            };
            let expected_area = 4.0 * sweep.abs();
            near(geometry.profiles[0].area(geometry), expected_area);
            sweep
        })
        .collect();
    sweeps.sort_by(f64::total_cmp);
    assert_eq!(sweeps.len(), 2);
    near(sweeps[0], -1.5 * PI);
    near(sweeps[1], FRAC_PI_2);
}

#[rstest]
#[case("Rim", false)]
#[case("Rim.support", true)]
fn bounded_incidence_differs_from_support(#[case] support: &str, #[case] is_feasible: bool) {
    let source = TRIM.replace("point O, A, B", "point O, A, B, P").replace(
        "Rim.sweep = -90",
        &format!("Rim.sweep = -90\n        P = (-4, 0)\n        on P {support}"),
    );
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status.is_feasible(), is_feasible, "{report:?}");
}

#[rstest]
#[case(2)]
#[case(-2)]
fn elliptical_sweep_is_an_eccentric_angle_independent_of_minor_tip_side(#[case] y: i32) {
    let source = format!(
        "sketch ellipse_sweep
    point O, A, B, P
    construction ellipse Guide = O axes A B
    ellipse Rim = Guide from A to P
    constrain
        O = origin
        A = (4, 0)
        B = (0, {y})
        Rim.sweep = -45",
    );
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    let geometry = report.geometry.unwrap();
    let endpoint = geometry.points[3].position;
    near(endpoint.x, 2.0 * SQRT_2);
    near(endpoint.y, SQRT_2);
    assert!((endpoint.y.atan2(endpoint.x) - FRAC_PI_4).abs() > 0.1);
}

#[test]
fn contact_tangency_and_contact_angle_read_bounded_ellipse_geometry() {
    let source = TRIM
        .replace("point O, A, B", "point O, A, B, L, R")
        .replace("line Base", "construction line Edge = L -- R\n    line Base")
        .replace("Rim.sweep = -90", "Rim.sweep = -90\n        Edge = (4, -1) -- (4, 1)\n        tangent Edge Rim at A\n        angle Edge Rim at A = 0");
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
}

#[test]
fn preview_refreshes_axis_edits_and_keeps_ellipse_identity() {
    let mut preview = PreviewSolver::default();
    let before = preview.solve(parse(BORE).unwrap());
    let revised = BORE.replace("Bore.major = 4", "Bore.major = 5");
    let after = preview.solve(parse(&revised).unwrap());
    let fresh = solve(&parse(&revised).unwrap());
    for report in [&*before, &*after, &fresh] {
        assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    }
    near(
        after.geometry.as_ref().unwrap().curves[0].bounds().max.x,
        5.0,
    );
    near(
        after.geometry.as_ref().unwrap().profiles[0].area(after.geometry.as_ref().unwrap()),
        fresh.geometry.as_ref().unwrap().profiles[0].area(fresh.geometry.as_ref().unwrap()),
    );
}

#[test]
fn a_large_independent_dimension_does_not_allow_swapped_semiaxes() {
    let source = "sketch scale
    point O, A, B, L, R
    ellipse Bore = O axes A B
    construction line Long = L -- R
    constrain
        O = origin
        A = (0.001, 0)
        B = (0, 0.5)
        L = origin
        R = (1000000000, 0)
        length Long = 1000000000";
    assert!(!solve(&parse(source).unwrap()).status.is_feasible());
}

#[test]
fn incompatible_signed_trim_sweeps_are_inconsistent() {
    let source = TRIM.replace(
        "Rim.sweep = -90",
        "Rim.sweep = -90\n        Rim.sweep = 270",
    );
    assert_eq!(
        solve(&parse(&source).unwrap()).status,
        SolveStatus::Inconsistent
    );
}

#[test]
fn incidence_uses_actual_axes_when_the_sketch_scale_is_large() {
    let source = "sketch size
    point O, A, B, P, L, R
    ellipse Bore = O axes A B
    construction line Long = L -- R
    constrain
        O = origin
        A = (0.0000002, 0)
        B = (0, 0.0000001)
        P = (0.000001, 0)
        L = origin
        R = (1000000000, 0)
        length Long = 1000000000
        on P Bore";
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Inconsistent);
    assert!(report.diagnostics[0].message.contains("supporting ellipse"));
}
