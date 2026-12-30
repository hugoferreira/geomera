use geomera::{Boundary, Geometry, PathEdge, SolveStatus, hatch_strokes, parse, solve};
use std::f64::consts::PI;

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 1e-7, "{actual} != {expected}");
}

fn geometry(source: &str) -> Geometry {
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    report.geometry.unwrap()
}

#[test]
fn a_full_ellipse_nests_a_hole_and_clips_hatches_at_analytic_intersections() {
    let result = geometry(
        "sketch oblique_bore
    point O, M, N
    ellipse Outer = O axes M N
    circle Hole
    constrain
        O = (0, 0.5)
        M = (4, 0.5)
        N = (0, 2.5)
        Hole.center = O
        Hole.radius = 1
    render
        hatch Outer angle 0 spacing 1",
    );
    let [profile] = result.profiles.as_slice() else {
        panic!("expected a single profile, found {:?}", result.profiles);
    };
    assert!(matches!(profile.boundary, Boundary::Curve { curve: 0 }));
    assert!(matches!(
        profile.holes.as_slice(),
        [Boundary::Circle { circle: 0 }]
    ));
    near(profile.area(&result), 7.0 * PI);
    near(profile.perimeter(&result), 19.37689644109535 + 2.0 * PI);

    let mut center_strokes: Vec<_> = hatch_strokes(&result, 0.0)
        .into_iter()
        .filter(|stroke| (stroke[0].y - 0.5).abs() <= 1e-7)
        .map(|stroke| stroke.map(|p| p.x))
        .collect();
    center_strokes.sort_by(|a, b| a[0].total_cmp(&b[0]));
    assert_eq!(center_strokes.len(), 2);
    for (actual, expected) in center_strokes.iter().flatten().zip([-4.0, -1.0, 1.0, 4.0]) {
        near(*actual, expected);
    }
}

#[test]
fn a_trimmed_ellipse_closes_a_profile_with_lines_in_either_direction() {
    for (endpoints, sweep, reversed) in [("M to N", "-90", false), ("N to M", "90", true)] {
        let result = geometry(&format!(
            "sketch quarter_ellipse
    point O, M, N
    construction ellipse Guide = O axes M N
    ellipse Rim = Guide from {endpoints}
    line First = O -- M
    line Last = N -- O
    constrain
        O = origin
        M = (4, 0)
        N = (0, 2)
        Rim.sweep = {sweep}
    render
        hatch Rim angle 0 spacing 1"
        ));
        let [profile] = result.profiles.as_slice() else {
            panic!("expected a single profile, found {:?}", result.profiles);
        };
        let Boundary::Path { edges } = &profile.boundary else {
            panic!("expected the two lines and trimmed curve");
        };
        assert!(edges.contains(&PathEdge::Curve { curve: 1, reversed }));
        near(profile.area(&result), 2.0 * PI);
        near(profile.perimeter(&result), 6.0 + 19.37689644109535 / 4.0);

        let strokes = hatch_strokes(&result, 0.0);
        let [first, _] = strokes.as_slice() else {
            panic!("expected hatch rows at y=0.5 and y=1.5, found {strokes:?}");
        };
        near(first[0].x, 0.0);
        near(first[1].x, 15.0_f64.sqrt());
    }
}

#[test]
fn a_tangent_circle_and_ellipse_are_diagnosed_as_touching_boundaries() {
    let report = solve(
        &parse(
            "sketch touching
    point O, M, N
    ellipse Outer = O axes M N
    circle Neighbor
    constrain
        O = origin
        M = (4, 0)
        N = (0, 2)
        Neighbor.center = (5, 0)
        Neighbor.radius = 1",
        )
        .unwrap(),
    );
    assert_eq!(report.status, SolveStatus::Solved);
    assert!(report.geometry.unwrap().profiles.is_empty());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "intersecting_profiles")
    );
}

#[test]
fn complementary_trims_close_without_a_false_overlap_diagnostic() {
    let result = geometry(
        "sketch two_arcs
    point O, M, N
    construction ellipse Guide = O axes M N
    ellipse First = Guide from M to N
    ellipse Rest = Guide from N to M
    constrain
        O = origin
        M = (4, 0)
        N = (0, 2)
        First.sweep = -90
        Rest.sweep = -270",
    );
    let [profile] = result.profiles.as_slice() else {
        panic!("expected the two complementary curves to close");
    };
    assert!(matches!(&profile.boundary, Boundary::Path { edges } if edges.len() == 2));
    near(profile.area(&result), 8.0 * PI);
    near(profile.perimeter(&result), 19.37689644109535);
}

#[test]
fn internally_tangent_holes_are_diagnosed_with_solver_tolerance() {
    let source = include_str!("../examples/oblique-bore.geom");
    let solve_offset = |x| {
        let source = source.replace(
            "Hole.center = Bore.center",
            &format!("Hole.center = ({x}, 0)"),
        );
        solve(&parse(&source).unwrap())
    };

    let touching = solve_offset(3.0);
    assert_eq!(touching.status, SolveStatus::Solved);
    assert!(
        touching
            .diagnostics
            .iter()
            .any(|d| d.code == "intersecting_profiles")
    );
    assert!(touching.geometry.unwrap().profiles.is_empty());

    let separate = solve_offset(2.999);
    assert_eq!(separate.status, SolveStatus::Solved);
    assert!(
        !separate
            .diagnostics
            .iter()
            .any(|d| d.code == "intersecting_profiles")
    );
    let result = separate.geometry.unwrap();
    assert!(matches!(result.profiles.as_slice(), [profile] if profile.holes.len() == 1));
}

const PARABOLIC_SECTION: &str = "sketch reflector_section
    point V, F, P, Q
    parabola Rim = V focus F from P to Q
    line Chord = Q -- P
    constrain
        V = origin
        F = (0, 1)
        P = (-2, 1)
        Q = (2, 1)
    render
        hatch Rim angle 0 spacing 0.5";

#[test]
fn a_parabolic_section_closes_a_profile_and_clips_hatching() {
    let result = geometry(PARABOLIC_SECTION);
    let [profile] = result.profiles.as_slice() else {
        panic!("expected the parabolic segment and its chord to close");
    };
    assert!(matches!(&profile.boundary, Boundary::Path { edges } if edges.len() == 2));
    near(profile.area(&result), 8.0 / 3.0);
    near(
        profile.perimeter(&result),
        4.0 + 2.0 * (2.0_f64.sqrt() + 1.0_f64.asinh()),
    );

    let strokes = hatch_strokes(&result, 0.0);
    let [first, _] = strokes.as_slice() else {
        panic!("expected two interior hatch rows, found {strokes:?}");
    };
    near(first[0].y, 0.25);
    near(first[0].x, -1.0);
    near(first[1].x, 1.0);
}

#[test]
fn a_hyperbolic_section_closes_a_profile_and_clips_hatching() {
    let result = geometry(
        "sketch hyperbolic_section
    point O, A, B, P, Q
    hyperbola Rim = O axes A B from P to Q
    line Chord = Q -- P
    constrain
        O = origin
        A = (3, 0)
        B = (0, 2)
        P = (4.242640687119285, -2)
        Q = (4.242640687119285, 2)
    render
        hatch Rim angle 0 spacing 1",
    );
    let [profile] = result.profiles.as_slice() else {
        panic!("expected the hyperbola branch and its chord to close");
    };
    assert!(matches!(&profile.boundary, Boundary::Path { edges } if edges.len() == 2));
    near(
        profile.area(&result),
        6.0 * (2.0_f64.sqrt() - 1.0_f64.asinh()),
    );
    near(profile.perimeter(&result), 8.83448150466473);

    let strokes = hatch_strokes(&result, 0.0);
    let [_, _, third, _] = strokes.as_slice() else {
        panic!("expected four interior hatch rows, found {strokes:?}");
    };
    near(third[0].y, 0.5);
    near(third[0].x, 0.75 * 17.0_f64.sqrt());
    near(third[1].x, 3.0 * 2.0_f64.sqrt());
}

#[test]
fn a_circle_tangent_to_the_parabola_diagnoses_crossing_profiles() {
    let source = PARABOLIC_SECTION
        .replace("    constrain", "    circle Neighbor\n    constrain")
        .replace(
            "    render",
            "        Neighbor = (0, -1) radius 1\n    render",
        );
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    assert!(report.geometry.unwrap().profiles.is_empty());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "intersecting_profiles")
    );
}

#[rstest::rstest]
#[case(0.8, true)]
#[case(0.0, true)]
#[case(-0.01, false)]
fn parabolic_boundaries_cross_touch_or_stay_separate(#[case] height: f64, #[case] intersect: bool) {
    let source = PARABOLIC_SECTION
        .replace("    point V, F, P, Q", "    point V, F, P, Q, W, G, R, S")
        .replace(
            "    constrain",
            "    parabola Opposite = W focus G from R to S\n    line Cap = S -- R\n    constrain",
        )
        .replace(
            "    render",
            &format!(
                "        W = (0, {height})\n        G = (0, {y})\n        R = (-2, {y})\n        S = (2, {y})\n    render",
                y = height - 1.0
            ),
        );
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    assert_eq!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "intersecting_profiles"),
        intersect
    );
    let result = report.geometry.unwrap();
    assert_eq!(result.profiles.len(), if intersect { 0 } else { 2 });
}

#[test]
fn a_cubic_spline_and_chord_close_an_area_nine_profile() {
    let result = geometry(
        "sketch smooth_transition
    point A, B, C, D
    spline Edge = controls A, B, C, D
    line Chord = D -- A
    constrain
        A = origin
        B = (2, 4)
        C = (4, 2)
        D = (6, 0)
    render
        hatch Edge angle 0 spacing 0.5",
    );
    let [profile] = result.profiles.as_slice() else {
        panic!("expected the spline and its chord to close");
    };
    near(profile.area(&result), 9.0);
    near(profile.perimeter(&result), 13.868_132_552_558_4);
    assert!(!hatch_strokes(&result, 0.0).is_empty());
}

#[test]
fn rational_spline_hatching_respects_the_outer_curve_and_a_hole() {
    let result = geometry(
        "sketch rational_profile
    point O, A, B, C
    spline Rim = controls A, B, C degree 2 weights 1, 0.7071067811865476, 1 knots 0, 0, 0, 1, 1, 1
    line First = O -- A
    line Last = C -- O
    circle Hole
    constrain
        O = origin
        A = (2, 0)
        B = (2, 2)
        C = (0, 2)
        Hole = (0.5, 0.5) radius 0.1
    render
        hatch Rim angle 0 spacing 0.2",
    );
    let [profile] = result.profiles.as_slice() else {
        panic!("expected a rational spline profile");
    };
    assert!(matches!(
        profile.holes.as_slice(),
        [Boundary::Circle { circle: 0 }]
    ));
    near(profile.area(&result), PI * 0.99);
    near(profile.perimeter(&result), 4.0 + PI * 1.2);
    let row: Vec<_> = hatch_strokes(&result, 0.0)
        .into_iter()
        .filter(|stroke| (stroke[0].y - 0.5).abs() <= 1e-7)
        .collect();
    let [left, right] = row.as_slice() else {
        panic!("expected two hatch spans split by the hole, found {row:?}");
    };
    for (actual, expected) in left
        .iter()
        .chain(right)
        .zip([0.0, 0.4, 0.6, 15.0_f64.sqrt() / 2.0])
    {
        near(actual.x, expected);
    }
}

#[test]
fn a_closed_single_edge_spline_can_bound_material() {
    let result = geometry(
        "sketch closed_spline
    point O, A, B
    spline Rim = controls O, A, B, O
    constrain
        O = origin
        A = (2, 4)
        B = (-2, 4)
    render
        hatch Rim angle 0 spacing 0.5",
    );
    let [profile] = result.profiles.as_slice() else {
        panic!("expected one closed spline boundary");
    };
    assert!(matches!(profile.boundary, Boundary::Curve { curve: 0 }));
    near(profile.area(&result), 12.0 / 5.0);
    assert!(!hatch_strokes(&result, 0.0).is_empty());
}

#[test]
fn a_looping_spline_is_not_a_material_profile() {
    let report = solve(
        &parse(
            "sketch looped_spline
    point A, B, C, D
    spline Rim = controls A, B, C, D
    line Chord = D -- A
    constrain
        A = origin
        B = (3, 3)
        C = (-2, 3)
        D = (1, 0)",
        )
        .unwrap(),
    );
    assert_eq!(report.status, SolveStatus::Solved);
    assert!(report.geometry.unwrap().profiles.is_empty());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "invalid_profile")
    );
}
