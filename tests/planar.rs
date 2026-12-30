use geomera::{SolveReport, SolveStatus, parse, solve};

fn solve_body(body: &str) -> SolveReport {
    solve(&parse(body).unwrap())
}

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
}

#[test]
fn explicit_coincidence_closes_profiles_without_merging_named_points() {
    let source = r"sketch triangle
    point A, B, C, D
    line AB=A--B
    line BC=B--C
    line CD=C--D
    constrain
        A=origin
        B=(6,0)
        C=(0,4)
";
    let open = format!("{source}        D=(0,0)\n");
    assert!(solve_body(&open).geometry.unwrap().profiles.is_empty());
    let soft = format!("{source}        prefer CD.end = A\n");
    assert!(solve_body(&soft).geometry.unwrap().profiles.is_empty());
    let closed = format!("{source}        CD.end = A\n");
    let geometry = solve_body(&closed).geometry.unwrap();
    assert_eq!(geometry.profiles.len(), 1);
    assert_eq!(geometry.points.len(), 4);
    assert_eq!(geometry.lines[2].end, 3);
    assert_eq!(geometry.point_vertices, [0, 1, 2, 0]);

    let collapsed = format!("{closed}        B = C\n");
    assert_eq!(solve_body(&collapsed).status, SolveStatus::Inconsistent);
}

#[test]
fn supports_bounded_incidence_and_same_coordinate_constraints() {
    let sketch = r"sketch layout
    point A, B, C, P
    line AB=A--B
    circle H, J
    constrain
        A=origin
        B=(4,0)
        C.x=2
        horizontal A C=3
        H.center=midpoint(AB.start, AB.end)
        H.diameter=4
        J.center=H.center
        J.diameter=2
        on P AB
        vertical P C
";
    let report = solve_body(sketch);
    assert_eq!(report.degrees_of_freedom, Some(0));
    let geometry = report.geometry.unwrap();
    near(geometry.points[3].position.x, 2.0);
    near(geometry.points[3].position.y, 0.0);
    near(geometry.circles[1].center.x, 2.0);

    let outside = sketch.replace("C.x=2", "C.x=5");
    assert!(!solve_body(&outside).status.is_feasible());
    let extension = outside.replace("on P AB", "on P supporting AB");
    assert!(solve_body(&extension).status.is_feasible());
    let boundary = sketch.replace("vertical P C", "prefer P=A");
    assert_eq!(solve_body(&boundary).degrees_of_freedom, Some(1));
}

#[test]
fn composes_midpoint_collinearity_and_reflection() {
    let sketch = r"sketch symmetry
    point A, B, C, D, M, P, Q
    construction line AB=A--B
    construction line CD=C--D
    circle H
    constrain
        A=(1,2)
        B=(4,3)
        symmetric AB CD about x_axis reversed
        M=midpoint(CD.start,CD.end)
        symmetric A Q around M
        H.center=M
        H.diameter=4
        on P H
        collinear H.center P Q
        prefer vertical M P=2
";
    let report = solve_body(sketch);
    assert!(report.status.is_feasible(), "{:?}", report.diagnostics);
    let geometry = report.geometry.unwrap();
    near(geometry.points[2].position.x, 4.0);
    near(geometry.points[3].position.y, -2.0);
    near(geometry.points[4].position.y, -2.5);
    near(geometry.points[6].position.y, -7.0);
    near(geometry.points[5].position.x, 2.5 + 3.0 / 22.5_f64.sqrt());
}

#[test]
fn invalid_operand_types_are_rejected_at_the_statement_line() {
    let diagnostic = parse(
        "sketch wrong\n    point A\n    circle H\n    constrain\n        on A supporting H\n",
    )
    .unwrap_err();
    assert_eq!(diagnostic.line, Some(5));
    assert!(diagnostic.message.contains("declared line"));
}

#[test]
fn incidence_on_a_short_support_checks_its_full_offset() {
    let report = solve_body(
        r"sketch small_support
    point A, B, P
    line L=A--B
    construction circle H
    constrain
        A=origin
        B=(0.00000001,0)
        P=(0,10000)
        H.diameter=1000000000
        on P supporting L
",
    );
    if let Some(geometry) = report.geometry {
        let [a, b, p] = [0, 1, 2].map(|i| geometry.points[i].position);
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let offset = ((p.y - a.y) * dx - (p.x - a.x) * dy) / dx.hypot(dy);
        assert!(offset.abs() <= 1.000001, "false incidence at {offset}");
    }
}
