use geomera::{PreviewSolver, SolveStatus, SourceEntity, parse, parse_with_source_map, solve};
use rstest::rstest;

fn source(declaration: &str, constraints: &str) -> String {
    format!(
        "sketch extension
    point A, B
    line Guide = A -- B
    point Hit = extended(Guide, Target)
    {declaration}
    constrain
        Guide = (0, 7) -- (28, 7)
        {constraints}"
    )
}

#[rstest]
#[case("point Target", "Target = (43, 7)", 43.0)]
#[case("circle Target", "Target = (44, 7) radius 5", 39.0)]
#[case("circle Target", "Target = (33, 7) radius 5", 38.0)]
#[case("circle Target", "Target = (26, 7) radius 5", 31.0)]
#[case("circle Target", "Target = (44, 12) radius 5", 44.0)]
#[case(
    "line Target = U -- V\n    point U, V",
    "Target = (38, 7) -- (38, 20)",
    38.0
)]
#[case(
    "arc Target = U -- V around O\n    point U, V, O",
    "Target = (44, 12) -- (44, 2) around (44, 7)\n        Target.sweep = 180",
    49.0
)]
fn extended_selects_the_first_forward_hit(
    #[case] declaration: &str,
    #[case] constraints: &str,
    #[case] expected: f64,
) {
    let source = source(declaration, constraints);
    let (sketch, links) = parse_with_source_map(&source).unwrap();
    let extension = &links.constraints()[0];
    assert_eq!(extension.kind, geomera::ConstraintKind::Extended);
    assert_eq!(
        &extension.entities[..2],
        [SourceEntity::Point(2), SourceEntity::Line(0)]
    );
    assert_eq!(extension.entities.len(), 3);
    let report = solve(&sketch);
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    for geometry in report.geometry.iter().chain(&report.alternatives) {
        let hit = geometry.points[2].position;
        assert!((hit.x - expected).abs() < 1e-6, "{hit:?}");
        assert!((hit.y - 7.0).abs() < 1e-6, "{hit:?}");
    }
}

#[rstest]
#[case("point Target", "Target = (28, 7)", "past the guide end")]
#[case("point Target", "Target = (20, 7)", "past the guide end")]
#[case("point Target", "Target = (40, 9)", "past the guide end")]
#[case("circle Target", "Target = (15, 7) radius 5", "no forward hit")]
#[case(
    "line Target = U -- V\n    point U, V",
    "Target = (40, 7) -- (45, 7)",
    "overlaps"
)]
#[case(
    "line Target = U -- V\n    point U, V",
    "Target = (15, 7) -- (28, 7)",
    "no forward hit"
)]
fn invalid_extensions_are_diagnosed_on_the_declaration(
    #[case] declaration: &str,
    #[case] constraints: &str,
    #[case] expected: &str,
) {
    let report = solve(&parse(&source(declaration, constraints)).unwrap());
    assert!(!report.status.is_feasible(), "{report:?}");
    assert!(
        report.diagnostics.iter().any(|item| {
            item.code == "extension_hit" && item.line == Some(4) && item.message.contains(expected)
        }),
        "{:?}",
        report.diagnostics
    );
}

#[test]
fn extended_recomputes_the_nearest_hit_despite_a_farther_preference() {
    let source = source(
        "circle Target",
        "Target = (44, 7) radius 5\n        prefer Hit = (49, 7)",
    );
    let mut preview = PreviewSolver::default();
    for (text, expected) in [
        (source.clone(), 39.0),
        (source.replace("(44, 7)", "(46, 7)"), 41.0),
    ] {
        let report = preview.solve(parse(&text).unwrap());
        assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
        let hit = report.geometry.as_ref().unwrap().points[2].position;
        assert!((hit.x - expected).abs() < 1e-6, "{hit:?}");
    }
}

#[test]
fn a_driven_hit_can_locate_a_movable_boundary() {
    let source = source(
        "circle Target\n    point Center",
        "Target.center = Center\n        Center.y = 7\n        Target.radius = 5\n        Hit = (39, 7)",
    );
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    for geometry in report.geometry.iter().chain(&report.alternatives) {
        assert!((geometry.circles[0].center.x - 44.0).abs() < 1e-6);
    }
}

#[test]
fn extended_keeps_forward_direction_and_rejects_support_qualifiers() {
    let source = source("circle Target", "Target = (-8, 7) radius 2")
        .replace("(0, 7) -- (28, 7)", "(28, 7) -- (0, 7)");
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    let hit = report.geometry.unwrap().points[2].position;
    assert!((hit.x + 6.0).abs() < 1e-6, "{hit:?}");
    let error =
        parse(&source.replace("extended(Guide, Target)", "extended(Guide, Target.support)"))
            .unwrap_err();
    assert_eq!(error.line, Some(4));
    assert!(error.message.contains("remove '.support'"));
}

#[rstest]
#[case("line Boundary = U -- V\n    point U, V", "Boundary = (-6, -10) -- (-6, 10)", -90, (-6.0, 8.0))]
#[case("line Boundary = U -- V\n    point U, V", "Boundary = (-6, -10) -- (-6, 10)", 90, (-6.0, -8.0))]
#[case("line Boundary = U -- V\n    point U, V", "Boundary = (-10, -10) -- (-10, 10)", -90, (-10.0, 0.0))]
#[case("circle Boundary", "Boundary = (0, -8) radius 6", -90, (-6.0, -8.0))]
#[case("circle Boundary", "Boundary = (-15, 0) radius 5", -90, (-10.0, 0.0))]
#[case("arc Boundary = U -- V around W\n    point U, V, W",
    "Boundary = (0, -2) -- (0, -14) around (0, -8)\n        Boundary.sweep = 180",
    -90, (6.0, -8.0))]
#[case("point Boundary", "Boundary = (10, 0)", -90, (10.0, 0.0))]
fn arc_extension_selects_the_first_hit_on_the_remaining_sweep(
    #[case] declaration: &str,
    #[case] boundary: &str,
    #[case] guide_sweep: i32,
    #[case] expected: (f64, f64),
) {
    let source = format!(
        "sketch arc_extension
    point A, B, O
    construction arc Guide = A -- B around O
    point Hit = extended(Guide, Boundary)
    arc Tail = B -- Hit
    {declaration}
    constrain
        O = origin
        A = (10, 0)
        Guide.sweep = {guide_sweep}
        {boundary}
        continue Tail Guide"
    );
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    for geometry in report.geometry.iter().chain(&report.alternatives) {
        let hit = geometry.points[3].position;
        assert!((hit.x - expected.0).abs() < 1e-5, "{hit:?}");
        assert!((hit.y - expected.1).abs() < 1e-5, "{hit:?}");
        let [guide, tail, ..] = geometry.arcs.as_slice() else {
            panic!("expected guide and tail");
        };
        assert_eq!(guide.center, tail.center);
        assert!((guide.radius - tail.radius).abs() < 1e-6);
        assert_eq!(guide.sweep.signum(), tail.sweep.signum());
        assert!(guide.sweep.abs() + tail.sweep.abs() <= std::f64::consts::TAU + 1e-7);
    }
}

#[rstest]
#[case("point Boundary", "Boundary = (0, 10)")]
#[case("point Boundary", "Boundary = (0, -9)")]
#[case("circle Boundary", "Boundary = (0, 0) radius 10")]
fn arc_extension_rejects_the_guide_end_off_circle_points_and_overlap(
    #[case] declaration: &str,
    #[case] boundary: &str,
) {
    let source = format!(
        "sketch invalid
    point A, B, O
    construction arc Guide = A -- B around O
    point Hit = extended(Guide, Boundary)
    {declaration}
    constrain
        Guide = (10, 0) -- (0, 10) around (0, 0)
        Guide.sweep = -90
        {boundary}"
    );
    let report = solve(&parse(&source).unwrap());
    assert!(!report.status.is_feasible(), "{report:?}");
    assert!(
        report
            .diagnostics
            .iter()
            .any(|item| item.code == "extension_hit" && item.line == Some(4))
    );
}

#[rstest]
#[case(14, true)]
#[case(5, false)]
fn a_line_tail_starts_at_the_guide_end_and_moves_forward(#[case] end: i32, #[case] expected: bool) {
    let source = format!(
        "sketch continue_line
    point A, B, C, D
    construction line Guide = A -- B
    line Tail = C -- D
    constrain
        Guide = (0, 0) -- (10, 0)
        D = ({end}, 0)
        continue Tail Guide"
    );
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status.is_feasible(), expected, "{report:?}");
    if let Some(geometry) = report.geometry {
        assert_eq!(report.status, SolveStatus::Solved);
        let start = geometry.points[2].position;
        assert!((start.x - 10.0).abs() < 1e-7 && start.y.abs() < 1e-7);
    }
}

#[test]
fn continue_is_hard_and_requires_compatible_guides() {
    let source = include_str!("../examples/extend-arc-to-path.geom");
    let soft = source.replace("continue Tail Guide", "prefer continue Tail Guide");
    assert!(
        parse(&soft)
            .unwrap_err()
            .message
            .contains("'continue' is a hard constraint")
    );
    let mixed = source.replace("continue Tail Guide", "continue Tail Boundary");
    assert!(
        parse(&mixed)
            .unwrap_err()
            .message
            .contains("requires two lines or two arcs")
    );
}
