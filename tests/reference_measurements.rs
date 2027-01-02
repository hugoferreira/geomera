use geomera::{PreviewSolver, ReferenceUnit, SolveStatus, parse, parse_with_source_map, solve};

const EXAMPLE: &str = include_str!("../examples/reference-measurements.geom");

#[test]
fn named_measurements_are_read_only_and_branch_local() {
    let source = EXAMPLE.replace("B = (30, 0)", "B = (30, 0)\n        Base.length = 30");
    let (sketch, map) = parse_with_source_map(&source).unwrap();
    let line = source
        .lines()
        .position(|row| row.contains("dimension (span)"))
        .unwrap()
        + 1;
    let report = solve(&sketch);
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    assert_eq!(report.degrees_of_freedom, Some(0));
    let geometry = report.geometry.unwrap();
    let values = geometry.reference_measurements;
    assert_eq!(
        values.iter().map(|v| v.unit).collect::<Vec<_>>(),
        [
            ReferenceUnit::Length,
            ReferenceUnit::Area,
            ReferenceUnit::Length,
        ]
    );
    assert_eq!(values[0].value, Some(30.0));
    assert!((values[1].value.unwrap() - (480.0 - 16.0 * std::f64::consts::PI)).abs() < 1e-8);
    assert!((values[2].value.unwrap() - (92.0 + 8.0 * std::f64::consts::PI)).abs() < 1e-8);
    assert!(
        map.dimension(geomera::DimensionId::Annotation(line))
            .unwrap()
            .target
            .is_none()
    );

    let branched = solve(
        &parse(
            "sketch signed_span
    reference signed = projection(A, B, X)
    point A, B
    line Rail = A -- B
    constrain
        A = origin
        horizontal Rail
        Rail.length = 10",
        )
        .unwrap(),
    );
    let mut signed: Vec<_> = branched
        .geometry
        .iter()
        .chain(&branched.alternatives)
        .map(|geometry| geometry.reference_measurements[0].value.unwrap())
        .collect();
    signed.sort_by(f64::total_cmp);
    assert_eq!(signed.len(), 2);
    assert!((signed[0] + 10.0).abs() < 1e-7 && (signed[1] - 10.0).abs() < 1e-7);
}

#[test]
fn reference_edits_refresh_both_cached_geometry_and_new_solves() {
    let mut preview = PreviewSolver::default();
    let first = preview.solve(parse(EXAMPLE).unwrap());
    let updated = EXAMPLE.replace(
        "reference span = Base.length",
        "reference span = Right.length",
    );
    let second = preview.solve(parse(&updated).unwrap());
    assert_eq!(second.degrees_of_freedom, first.degrees_of_freedom);
    assert_eq!(
        second.geometry.as_ref().unwrap().reference_measurements[0].value,
        Some(16.0)
    );

    let updated = updated.replace("Bore = (15, 8) radius 4", "Bore = (15, 8) radius 3");
    let third = preview.solve(parse(&updated).unwrap());
    let fresh = solve(&parse(&updated).unwrap());
    let scoped = third.geometry.as_ref().unwrap();
    let fresh = fresh.geometry.as_ref().unwrap();
    for (scoped, fresh) in scoped
        .reference_measurements
        .iter()
        .zip(&fresh.reference_measurements)
    {
        assert_eq!(scoped.name, fresh.name);
        assert_eq!(scoped.unit, fresh.unit);
        assert!((scoped.value.unwrap() - fresh.value.unwrap()).abs() < 1e-8);
    }
}

#[test]
fn an_open_boundary_reports_no_profile_measurement() {
    let source = EXAMPLE.replace("line Left = D -- A", "");
    let report = solve(&parse(&source).unwrap());
    assert!(report.status.is_feasible());
    assert_eq!(
        report.geometry.unwrap().reference_measurements[1].value,
        None
    );
}

#[test]
fn a_contextual_reference_name_does_not_shadow_explicit_dimensions() {
    let source = EXAMPLE
        .replace(
            "reference span = Base.length",
            "reference length = Bore.radius",
        )
        .replace(
            "dimension (span) below",
            "dimension Base.length below\n        dimension (length)",
        );
    let report = solve(&parse(&source).unwrap());
    let geometry = report.geometry.unwrap();
    let svg = geomera::render_svg(&geometry);
    assert!(svg.contains(">30 mm</text>"));
    assert!(svg.contains(">(R4 mm)</text>"));
}
