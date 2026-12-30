use geomera::{SolveStatus, parse, solve};
use rstest::rstest;

const PARABOLA: &str = include_str!("../examples/parabolic-reflector.geom");
const HYPERBOLA: &str = include_str!("../examples/hyperbolic-section.geom");

#[rstest]
#[case(PARABOLA, (3.0, 2.25), "Reflector")]
#[case(HYPERBOLA, (5.408326913195984, 3.0), "Rim")]
fn a_point_on_extended_support_is_outside_the_trim(
    #[case] source: &str,
    #[case] (x, y): (f64, f64),
    #[case] name: &str,
) {
    for (suffix, expected) in [("", false), (".support", true)] {
        let source = source.replace("P, Q\n", "P, Q, Other\n").replace(
            "\n    render",
            &format!("\n        Other = ({x}, {y})\n        on Other {name}{suffix}\n    render"),
        );
        let report = solve(&parse(&source).unwrap());
        assert_eq!(report.status.is_feasible(), expected, "{report:?}");
    }
}

#[test]
fn hyperbola_support_preserves_the_authored_branch() {
    let source = HYPERBOLA.replace("P, Q\n", "P, Q, Other\n").replace(
        "\n    render",
        "\n        Other = (-3, 0)\n        on Other Rim.support\n    render",
    );
    let report = solve(&parse(&source).unwrap());
    assert!(!report.status.is_feasible(), "{report:?}");
}

#[test]
fn the_named_conic_anchors_are_source_point_aliases() {
    let source = PARABOLA.replace(
        "\n    render",
        "\n        Reflector.vertex = origin\n        Reflector.focus = (0, 1)\n    render",
    );
    assert_eq!(solve(&parse(&source).unwrap()).status, SolveStatus::Solved);
    assert!(parse(&source.replace("Reflector.focus", "Reflector.center")).is_err());
}

#[test]
fn reversed_open_conic_trims_reverse_directed_tangents() {
    for source in [PARABOLA, HYPERBOLA] {
        let normal = solve(&parse(source).unwrap());
        let opposite = solve(&parse(&source.replace("from P to Q", "from Q to P")).unwrap());
        let forward = normal.geometry.unwrap();
        let reverse = opposite.geometry.unwrap();
        let a = forward.curves[0].tangent_at(0.5);
        let b = reverse.curves[0].tangent_at(0.5);
        assert!((a.x + b.x).hypot(a.y + b.y) < 1e-7);
    }
}

#[rstest]
#[case(
    "point V, F, P, Q\n    parabola Rim = V focus F from P to Q",
    "V = origin\n        F = (0, 1000000000)\n        P = origin\n        Q = (0, 0.1)"
)]
#[case(
    "point O, A, B, P, Q\n    hyperbola Rim = O axes A B from P to Q",
    "O = origin\n        A = (500000000, 0)\n        B = (0, 500000000)\n        P = A\n        Q = (500000000.1, 0)"
)]
fn conic_trims_cannot_publish_collapsed_parameter_intervals(
    #[case] declarations: &str,
    #[case] constraints: &str,
) {
    let source =
        format!("sketch collapse\n    {declarations}\n    constrain\n        {constraints}");
    let report = solve(&parse(&source).unwrap());
    if let Some(geometry) = report.geometry {
        let curve = &geometry.curves[0];
        assert_ne!(curve.point_at(0.0), curve.point_at(1.0));
    }
}

#[rstest]
#[case(PARABOLA, "Reflector.focal = 1", "Reflector.focal = -1")]
#[case(HYPERBOLA, "Rim.transverse = 3", "Rim.transverse = 0")]
fn conic_semiaxis_and_focal_dimensions_require_positive_targets(
    #[case] source: &str,
    #[case] original: &str,
    #[case] changed: &str,
) {
    let error = parse(&source.replace(original, changed)).unwrap_err();
    assert!(error.message.contains("dimensions must be at least"));
}
