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
