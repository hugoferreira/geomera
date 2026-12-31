use crate::{Geometry, SolveReport, hatch_strokes, parse, solve};

pub(crate) const ELLIPTIC_TRIM: &str = include_str!("../examples/elliptic-trim.geom");
pub(crate) const ROUNDED_SLOT: &str = include_str!("../examples/rounded-slot.geom");
pub(crate) const TRIMMED_GRID_RETRY: &str =
    include_str!("../tests/fixtures/drag/trimmed_grid_retry.geom");

#[track_caller]
pub(crate) fn solve_source(source: &str) -> SolveReport {
    solve(&parse(source).unwrap_or_else(|error| panic!("{error}\n\n{source}")))
}

#[track_caller]
pub(crate) fn solve_geometry(source: &str) -> Geometry {
    let report = solve_source(source);
    match report.geometry {
        Some(geometry) => geometry,
        None => panic!("expected geometry: {report:?}"),
    }
}

#[track_caller]
pub(crate) fn assert_hatches_match(actual: &Geometry, expected: &Geometry, tolerance: f64) {
    let actual = hatch_strokes(actual, 0.0);
    let expected = hatch_strokes(expected, 0.0);
    assert_eq!(actual.len(), expected.len());
    for (a, b) in actual.iter().flatten().zip(expected.iter().flatten()) {
        assert!(a.minus(*b).norm() < tolerance, "{a:?} != {b:?}");
    }
}
