use geomera::{SolveStatus, SourceEntity, parse, parse_with_source_map, solve};
use rstest::rstest;

#[test]
fn lattice_length_keeps_both_signed_branches() {
    let source = "sketch rail
    point A, B
    line AB = A -- B
    constrain
        A = origin
        horizontal AB
        AB.length = 10
        snap B, AB.end
    grid 5";
    let (sketch, source_map) = parse_with_source_map(source).unwrap();
    assert_eq!(
        source_map.constraints().last().unwrap().entities,
        [SourceEntity::Point(1)]
    );
    let report = solve(&sketch);
    assert_eq!(
        report.status,
        SolveStatus::Solved,
        "{:?}",
        report.diagnostics
    );
    assert_eq!(report.degrees_of_freedom, Some(0));
    let mut branches = Vec::new();
    for branch in report.geometry.iter().chain(&report.alternatives) {
        let point = branch.points[1].position;
        assert!(sketch.grid().unwrap().contains(point));
        assert_eq!(point.y, 0.0);
        assert_eq!(point.x.abs(), 10.0);
        branches.push(point.x);
    }
    branches.sort_by(f64::total_cmp);
    assert_eq!(branches, [-10.0, 10.0]);
}

#[test]
fn search_can_choose_a_non_nearest_site_to_satisfy_length() {
    let source = "sketch arm
    grid 5
    point A, B
    line Arm = A -- B
    constrain
        A = origin
        Arm.length = 5
        prefer B = (3, 4)
        snap B";
    let sketch = parse(source).unwrap();
    let report = solve(&sketch);
    assert_eq!(
        report.status,
        SolveStatus::Solved,
        "{:?}",
        report.diagnostics
    );
    assert_eq!(report.degrees_of_freedom, Some(0));
    let selected = report.geometry.as_ref().unwrap().points[1].position;
    assert_eq!((selected.x, selected.y), (0.0, 5.0));
    for geometry in report.geometry.iter().chain(&report.alternatives) {
        let point = geometry.points[1].position;
        assert!(sketch.grid().unwrap().contains(point));
        assert_eq!(point.x.hypot(point.y), 5.0);
    }
}

#[rstest]
#[case("", 5.0, 5.0)]
#[case("triangular", 7.5, 5.0 * 3_f64.sqrt() / 2.0)]
#[case("hexagonal", 7.5, 5.0 * 3_f64.sqrt() / 2.0)]
fn preferences_rank_feasible_grid_sites_without_pinning_other_coordinates(
    #[case] shape: &str,
    #[case] x: f64,
    #[case] y: f64,
) {
    let source = format!(
        "sketch centers
    grid 5 {shape}
    point Free
    circle Hole
    constrain
        Hole.radius = 1
        prefer Hole.center = (6.5, 4)
        snap Hole.center"
    );
    let sketch = parse(&source).unwrap();
    let report = solve(&sketch);
    assert_eq!(
        report.status,
        SolveStatus::Underdetermined,
        "{:?}",
        report.diagnostics
    );
    assert_eq!(report.degrees_of_freedom, Some(2));
    let geometry = report.geometry.unwrap();
    let center = geometry.circles[0].center;
    assert!(sketch.grid().unwrap().contains(center));
    assert!(
        (center.x - x).abs() < 1e-9 && (center.y - y).abs() < 1e-9,
        "{center:?}"
    );
}

#[test]
fn off_grid_hard_locks_are_a_proven_contradiction() {
    let source = "sketch locked
    grid 5 hexagonal
    point A, B
    constrain
        A = (0.5, 0)
        B = A
        snap B";
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Inconsistent);
    assert_eq!(report.diagnostics[0].line, Some(7));
    assert!(report.geometry.is_none());
}

#[test]
fn validates_the_published_world_space_site_without_normalization_round_trip() {
    let source = "sketch exact_site
    grid 2.5
    point A
    circle H
    constrain
        A = (600000017.5, 0)
        H.center = origin
        H.diameter = 1.1
        snap A";
    let sketch = parse(source).unwrap();
    let report = solve(&sketch);
    assert_eq!(
        report.status,
        SolveStatus::Solved,
        "{:?}",
        report.diagnostics
    );
    assert!(
        report
            .diagnostics
            .iter()
            .all(|item| item.code != "redundant")
    );
    let point = report.geometry.unwrap().points[0].position;
    assert_eq!(point.x, 600000017.5);
    assert!(sketch.grid().unwrap().contains(point));
}

#[test]
fn a_failed_grid_search_publishes_no_off_grid_geometry() {
    let source = "sketch gap
    grid 5
    point A, B
    line AB = A -- B
    constrain
        A = origin
        horizontal AB
        AB.length = 7
        snap B";
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Unresolved);
    assert_eq!(report.diagnostics[0].code, "grid_search");
    assert!(report.geometry.is_none());
}

#[rstest]
#[case("snap")]
#[case("snap A B")]
#[case("snap A,")]
#[case("snap Hole")]
#[case("prefer snap A")]
fn invalid_snap_forms_are_diagnosed_at_the_statement(#[case] constraint: &str) {
    let text = format!(
        "sketch invalid\n    grid 5\n    point A, B\n    circle Hole\n    constrain\n        {constraint}"
    );
    assert_eq!(parse(&text).unwrap_err().line, Some(6));
}

#[test]
fn snap_is_contextual_and_requires_a_source_grid() {
    assert!(parse("sketch invalid\n    point A\n    constrain\n        snap A").is_err());
    let source = "sketch contextual
    grid 5
    point snap
    constrain
        prefer snap = (3, 0)
        snap snap";
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    assert_eq!(report.geometry.unwrap().points[0].position.x, 5.0);
}
