use geomera::{Geometry, SolveReport, SolveStatus, parse, solve};

#[track_caller]
pub fn solve_source(source: &str) -> SolveReport {
    let sketch = parse(source).unwrap_or_else(|error| panic!("{error}\n\n{source}"));
    solve(&sketch)
}

#[allow(
    dead_code,
    reason = "Some integration test crates inspect the report directly."
)]
#[track_caller]
pub fn solved(source: &str) -> Geometry {
    let report = solve_source(source);
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    report.geometry.expect("solved sketch should have geometry")
}
