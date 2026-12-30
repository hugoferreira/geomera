use geomera::{ConstraintKind, SolveStatus, SourceEntity, parse, parse_with_source_map, solve};
use rstest::rstest;

const EXAMPLE: &str = include_str!("../examples/refraction.geom");

#[rstest]
#[case("(-8, 0) -- (8, 0)")]
#[case("(8, 0) -- (-8, 0)")]
fn an_oblique_ray_transmits_with_the_expected_direction(#[case] surface: &str) {
    let source = EXAMPLE.replace("(-8, 0) -- (8, 0)", surface);
    let (sketch, map) = parse_with_source_map(&source).unwrap();
    let constraint = map.constraints().last().unwrap();
    assert_eq!(constraint.kind, ConstraintKind::Refraction);
    assert_eq!(
        constraint.entities,
        [
            SourceEntity::Line(0),
            SourceEntity::Line(1),
            SourceEntity::Point(1),
            SourceEntity::Line(2),
        ]
    );
    let report = solve(&sketch);
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    let end = report.geometry.unwrap().points[2].position;
    assert!((end.x - 2.0).abs() < 1e-6);
    assert!((end.y - 21.0_f64.sqrt()).abs() < 1e-6);
}

#[test]
fn bounded_surface_requires_contact_on_the_segment() {
    let source = EXAMPLE.replace("(-8, 0) -- (8, 0)", "(1, 0) -- (8, 0)");
    let bounded = solve(&parse(&source).unwrap());
    assert!(!bounded.status.is_feasible());
    let supporting = source.replace("across Surface", "across Surface.support");
    let report = solve(&parse(&supporting).unwrap());
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
}

#[test]
fn a_ratio_below_the_critical_value_has_no_transmitted_branch() {
    let source = EXAMPLE.replace("1.5", "0.5");
    assert!(!solve(&parse(&source).unwrap()).status.is_feasible());
}

#[rstest]
#[case("ratio -1")]
#[case("ratio 0")]
#[case("ratio 2 mm")]
fn index_ratios_are_positive_and_unitless(#[case] target: &str) {
    let source = EXAMPLE.replace("ratio index_ratio", target);
    assert!(parse(&source).is_err());
}

#[test]
fn a_named_contact_connects_distinct_ray_endpoints() {
    let source = EXAMPLE
        .replace("A, Hit, B, U, V", "A, Hit, B, U, V, Entry, Exit")
        .replace("A -- Hit", "A -- Entry")
        .replace("Hit -- B", "Exit -- B");
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    let geometry = report.geometry.unwrap();
    assert_eq!(geometry.point_vertices[5], geometry.point_vertices[1]);
    assert_eq!(geometry.point_vertices[6], geometry.point_vertices[1]);
}

#[test]
fn a_small_index_ratio_does_not_allow_arbitrary_transmission_at_normal_incidence() {
    let source = EXAMPLE
        .replace("1.5", "1e-12")
        .replace("A = (-3, -4)", "A = (0, -1)")
        .replace("length Outgoing = 5", "B = (1, 1)");
    assert!(!solve(&parse(&source).unwrap()).status.is_feasible());

    let normal = source.replace("B = (1, 1)", "B = (0, 1)");
    assert_eq!(solve(&parse(&normal).unwrap()).status, SolveStatus::Solved);
}
