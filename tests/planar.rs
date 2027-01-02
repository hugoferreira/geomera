mod support;

use geomera::{SolveStatus, SourceEntity, parse, parse_with_source_map, solve};
use rstest::rstest;
use support::solve_source;

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
}

#[rstest]
#[case("(2, 2) -- (7, 7)", "(0, 0) -- (10, 10)", true)]
#[case("(0, 0) -- (10, 10)", "(0, 0) -- (10, 10)", true)]
#[case("(7, 7) -- (2, 2)", "(10, 10) -- (0, 0)", true)]
#[case("(7, 7) -- (2, 2)", "(0, 0) -- (10, 10)", false)]
#[case("(-1, -1) -- (7, 7)", "(0, 0) -- (10, 10)", false)]
#[case("(2, 2) -- (11, 11)", "(0, 0) -- (10, 10)", false)]
#[case("(2, 3) -- (7, 7)", "(0, 0) -- (10, 10)", false)]
fn line_along_enforces_bounded_order_and_incidence(
    #[case] part: &str,
    #[case] guide: &str,
    #[case] expected: bool,
) {
    let source = format!(
        "sketch portion
    point A, B, U, V
    line Kept = A -- B
    constrain
        Kept = {part}
        Guide = {guide}
        along Kept Guide
    construction line Guide = U -- V"
    );
    let (sketch, map) = parse_with_source_map(&source).unwrap();
    let constraint = &map.constraints()[2];
    assert_eq!(constraint.kind, geomera::ConstraintKind::Along);
    assert_eq!(
        constraint.entities,
        [SourceEntity::Line(0), SourceEntity::Line(1)]
    );
    let report = solve(&sketch);
    if expected {
        assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    } else {
        assert!(!report.status.is_feasible(), "{report:?}");
    }
}

#[rstest]
#[case("along Part Guide.support", "requires bounded lines or arcs")]
#[case("along Part Part", "two distinct entities")]
#[case("along Part X", "declared line or arc named 'X'")]
#[case("along Part Cap", "requires two lines or two arcs")]
#[case("prefer along Part Guide", "'along' is a hard constraint")]
fn invalid_line_guides_are_diagnosed_at_the_constraint(
    #[case] constraint: &str,
    #[case] message: &str,
) {
    let source = format!(
        "sketch invalid\n    point A, B, O\n    line Part = A -- B\n    line Guide = B -- A\n    arc Cap = A -- B around O\n    constrain\n        {constraint}"
    );
    let error = parse(&source).unwrap_err();
    assert_eq!(error.line, Some(7));
    assert!(error.message.contains(message), "{error}");
}

#[test]
fn along_remains_contextual_for_names_and_projections() {
    let report = solve_source(
        "sketch contextual
    point A, B, C, D
    line along = A -- B
    construction line Guide = C -- D
    constrain
        Guide = (0, 0) -- (10, 0)
        A = origin
        projection(A, B, Guide) = 5
        along along Guide",
    );
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    let geometry = report.geometry.unwrap();
    near(geometry.points[1].position.x, 5.0);
    near(geometry.points[1].position.y, 0.0);
}

#[rstest]
#[case("Cap", "Cutter", -9, 9, &[8.0])]
#[case("Cap.support", "Cutter", -9, 9, &[-8.0, 8.0])]
#[case("Cap", "Cutter", -9, -7, &[])]
#[case("Cap", "Cutter.support", -9, -7, &[8.0])]
fn intersection_uses_each_operands_own_bounds(
    #[case] arc: &str,
    #[case] cutter: &str,
    #[case] bottom: i32,
    #[case] top: i32,
    #[case] expected: &[f64],
) {
    let source = format!(
        "sketch crossing
    construction point P = intersection({arc}, {cutter})
    point A, B, O, U, V
    arc Cap = A -- B around O
    line Cutter = U -- V
    constrain
        A = (10, 0)
        O = origin
        Cap.sweep = -180
        Cutter = (-6, {bottom}) -- (-6, {top})
"
    );
    let (sketch, map) = parse_with_source_map(&source).unwrap();
    let incidences: Vec<_> = map
        .constraints()
        .iter()
        .filter(|entry| entry.statement.line == 1)
        .collect();
    assert_eq!(incidences.len(), 1);
    assert_eq!(
        incidences[0].entities,
        [
            SourceEntity::Point(0),
            SourceEntity::Arc(0),
            SourceEntity::Line(0)
        ]
    );
    let report = solve(&sketch);
    if expected.is_empty() {
        assert!(!report.status.is_feasible());
    } else {
        assert_eq!(report.status, SolveStatus::Solved);
    }
    let mut heights: Vec<_> = report
        .geometry
        .iter()
        .chain(&report.alternatives)
        .map(|geometry| {
            let point = &geometry.points[0];
            assert!(point.construction);
            near(point.position.x, -6.0);
            point.position.y
        })
        .collect();
    heights.sort_by(f64::total_cmp);
    assert_eq!(heights.len(), expected.len());
    for (&expected, actual) in expected.iter().zip(heights) {
        near(actual, expected);
    }
}

#[test]
fn intersection_is_contextual_and_accepts_axes() {
    let report = solve_source("sketch axes\n    point intersection = intersection(X,Y)");
    assert_eq!(report.status, SolveStatus::Solved);
    let point = &report.geometry.unwrap().points[0];
    assert_eq!(point.name, "intersection");
    near(point.position.x, 0.0);
    near(point.position.y, 0.0);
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
    assert!(solve_source(&open).geometry.unwrap().profiles.is_empty());
    let soft = format!("{source}        prefer CD.end = A\n");
    assert!(solve_source(&soft).geometry.unwrap().profiles.is_empty());
    let closed = format!("{source}        CD.end = A\n");
    let geometry = solve_source(&closed).geometry.unwrap();
    assert_eq!(geometry.profiles.len(), 1);
    assert_eq!(geometry.points.len(), 4);
    assert_eq!(geometry.lines[2].end, 3);
    assert_eq!(geometry.point_vertices, [0, 1, 2, 0]);

    let collapsed = format!("{closed}        B = C\n");
    assert_eq!(solve_source(&collapsed).status, SolveStatus::Inconsistent);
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
        projection(A, C, Y)=3
        H.center=midpoint(AB.start, AB.end)
        H.diameter=4
        J.center=H.center
        J.diameter=2
        on P AB
        vertical P C
";
    let report = solve_source(sketch);
    assert_eq!(report.degrees_of_freedom, Some(0));
    let geometry = report.geometry.unwrap();
    near(geometry.points[3].position.x, 2.0);
    near(geometry.points[3].position.y, 0.0);
    near(geometry.circles[1].center.x, 2.0);

    let outside = sketch.replace("C.x=2", "C.x=5");
    assert!(!solve_source(&outside).status.is_feasible());
    let extension = outside.replace("on P AB", "on P AB.support");
    assert!(solve_source(&extension).status.is_feasible());
    let boundary = sketch.replace("vertical P C", "prefer P=A");
    assert_eq!(solve_source(&boundary).degrees_of_freedom, Some(1));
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
        symmetric AB CD about X reversed
        M=midpoint(CD.start,CD.end)
        symmetric A Q around M
        H.center=M
        H.diameter=4
        on P H
        collinear H.center P Q
        prefer projection(M, P, X)=2
";
    let report = solve_source(sketch);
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
    let diagnostic =
        parse("sketch wrong\n    point A\n    circle H\n    constrain\n        on A H.support\n")
            .unwrap_err();
    assert_eq!(diagnostic.line, Some(5));
    assert!(diagnostic.message.contains("declared line"));
}

#[test]
fn incidence_on_a_short_support_checks_its_full_offset() {
    let report = solve_source(
        r"sketch small_support
    point A, B, P
    line L=A--B
    construction circle H
    constrain
        A=origin
        B=(0.00000001,0)
        P=(0,10000)
        H.diameter=1000000000
        on P L.support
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

#[test]
fn signed_distances_and_length_relationships_share_measurements() {
    let report = solve_source(
        r"sketch dimensions
    point A, B, C, D, E, F, P, Q
    construction line AB=A--B
    construction line CD=C--D
    construction line EF=E--F
    constrain
        A=origin
        B=(4,0)
        C=(0,2)
        E=(0,4)
        horizontal CD
        horizontal EF
        CD.length=2 * AB.length
        EF.length=CD.length - 3
        projection(C, D, X) = 8
        projection(E, F, X) = 5
        offset(P, AB)=-3
        projection(A, P, AB)=2
        offset(Q, CD)=offset(P, AB)
        Q.x=5
",
    );
    assert_eq!(
        report.degrees_of_freedom,
        Some(0),
        "{:?}",
        report.diagnostics
    );
    let points = report.geometry.unwrap().points;
    near(points[3].position.x, 8.0);
    near(points[5].position.x, 5.0);
    near(points[6].position.x, 2.0);
    near(points[6].position.y, -3.0);
    near(points[7].position.y, -1.0);
}

#[test]
fn bearings_are_directed_and_circle_dimensions_can_be_shared() {
    let report = solve_source(
        r"sketch angles
    point A, B, C, D
    construction line AB=A--B
    construction line CD=C--D
    construction circle H, J
    constrain
        A=origin
        B=(1,0)
        C=(0,4)
        angle(AB, CD)=120
        CD.length=2
        H.center=A
        J.center=C
        H.radius=3
        J.diameter=H.diameter
",
    );
    assert_eq!(
        report.degrees_of_freedom,
        Some(0),
        "{:?}",
        report.diagnostics
    );
    let geometry = report.geometry.unwrap();
    near(geometry.points[3].position.x, -1.0);
    near(geometry.points[3].position.y, 4.0 - 3.0_f64.sqrt());
    near(geometry.circles[1].radius, 3.0);

    let equal = solve_source(
        r"sketch same_angle
    point A, B, C
    construction line AB=A--B
    construction line AC=A--C
    constrain
        A=origin
        B=(0,2)
        angle(X, AC)=angle(X, AB)
        AC.length=3
",
    );
    let point = equal.geometry.unwrap().points[2].position;
    near(point.x, 0.0);
    near(point.y, 3.0);
}

#[test]
fn radius_and_diameter_conflicts_use_the_same_dimension() {
    let report = solve_source(
        "sketch radii\n    circle H\n    constrain\n        H.radius=4\n        H.diameter=6\n",
    );
    assert_eq!(report.status, SolveStatus::Inconsistent);
}

#[test]
fn positive_contact_angle_turns_clockwise() {
    let source = r"sketch contact_angle
    point A, B, P
    line Edge = A -- B
    circle H
    constrain
        Edge = (-2, 0) -- (2, 0)
        H = (1, 0) radius 1
        P = origin
        angle(Edge, H, P) = 90
";
    assert!(solve_source(source).status.is_feasible());
    assert!(
        !solve_source(&source.replace("= 90", "= -90"))
            .status
            .is_feasible()
    );
}

#[test]
fn zero_distance_fixes_both_coordinates_without_welding_profiles() {
    let report = solve_source(
        "sketch zero\n    point A, B\n    constrain\n        A=origin\n        distance(A, B)=0\n",
    );
    assert_eq!(report.degrees_of_freedom, Some(0));
    assert!(report.geometry.unwrap().point_vertices.is_empty());
}

#[test]
fn distance_to_a_named_line_preserves_the_signed_offset() {
    let report = solve_source(
        r"sketch names
    point A, B, P
    construction line Guide=A--B
    constrain
        A=origin
        B=(0,4)
        offset(P, Guide)=2
        P.y=3
",
    );
    let point = report.geometry.unwrap().points[2].position;
    near(point.x, -2.0);
    near(point.y, 3.0);
}

#[test]
fn measurement_keywords_remain_valid_point_names() {
    let report = solve_source(
        r"sketch keyword_names
    point length, distance, angle
    constrain
        length=origin
        distance=(1,2)
        angle=(2,3)
",
    );
    assert_eq!(report.status, SolveStatus::Solved);
}

#[test]
fn soft_dimensions_do_not_loosen_hard_residuals() {
    let sketch = "sketch conflict\n    point A,B\n    constrain\n        A=origin\n        B=(5,0)\n        distance(A, B)=6\n";
    assert!(!solve_source(sketch).status.is_feasible());
    assert!(
        !solve_source(&format!(
            "{sketch}        prefer distance(A, B)=1000000000\n"
        ))
        .status
        .is_feasible()
    );
}

#[test]
fn line_tangency_chooses_a_side_and_checks_the_contact() {
    let source = r"sketch side
    point A,B,P
    construction line AB=A--B
    circle H
    constrain
        A=(-5,0)
        B=(5,0)
        H.center.x=2
        H.radius=3
        tangent AB H left at P
";
    let left = solve_source(source);
    assert_eq!(left.status, SolveStatus::Solved, "{:?}", left.diagnostics);
    let left = left.geometry.unwrap();
    near(left.circles[0].center.y, 3.0);
    near(left.points[2].position.x, 2.0);
    near(left.points[2].position.y, 0.0);

    let right = solve_source(&source.replace("H left", "H right"))
        .geometry
        .unwrap();
    near(right.circles[0].center.y, -3.0);

    let either = solve_source(&source.replace("H left", "H"));
    assert_eq!(either.alternatives.len(), 1);
    let outside = source.replace("H.center.x=2", "H.center.x=7");
    assert!(!solve_source(&outside).status.is_feasible());
    let extended = outside.replace("tangent AB", "tangent AB.support");
    near(
        solve_source(&extended).geometry.unwrap().points[2]
            .position
            .x,
        7.0,
    );

    let endpoint = source.replace("H.center.x=2", "prefer H.center=(-5,3)");
    let report = solve_source(&endpoint);
    assert_eq!(report.degrees_of_freedom, Some(1));
    near(report.geometry.unwrap().points[2].position.x, -5.0);
}

#[test]
fn circle_tangency_distinguishes_internal_and_external_contact() {
    let source = r"sketch circles
    point P
    construction circle H,J
    constrain
        H.center=origin
        J.center.y=0
        H.radius=5
        J.radius=2
        tangent H J internal at P
";
    let internal = solve_source(source);
    assert_eq!(internal.alternatives.len(), 1, "{:?}", internal.diagnostics);
    for geometry in internal.geometry.iter().chain(&internal.alternatives) {
        near(geometry.circles[1].center.x.abs(), 3.0);
        near(
            geometry.points[0].position.x / geometry.circles[1].center.x,
            5.0 / 3.0,
        );
    }
    let external = solve_source(&source.replace("internal", "external"));
    assert_eq!(external.alternatives.len(), 1);
    for geometry in external.geometry.iter().chain(&external.alternatives) {
        near(geometry.circles[1].center.x.abs(), 7.0);
    }
    let coincident = source.replace("J.radius=2", "J.radius=5");
    assert!(!solve_source(&coincident).status.is_feasible());
}

#[test]
fn gaps_and_angles_have_explicit_geometry() {
    let source = r"sketch checked
    point A,B,C,D,P
    construction line AB=A--B
    construction line CD=C--D
    construction circle H,J
    constrain
        A=origin
        B=(10,0)
        C.x=0
        D.x=10
        gap(AB, CD)=-3
        H.center=(4,1)
        H.radius=1
        J.center.y=1
        J.center.x=9
        gap(H, J, external)=2
        angle(AB, H, P)=0
";
    let report = solve_source(source);
    assert_eq!(
        report.status,
        SolveStatus::Solved,
        "{:?}",
        report.diagnostics
    );
    let geometry = report.geometry.unwrap();
    near(geometry.points[2].position.y, -3.0);
    near(geometry.points[3].position.y, -3.0);
    near(geometry.points[4].position.x, 4.0);
    near(geometry.points[4].position.y, 0.0);
    near(geometry.circles[1].radius, 2.0);

    let circle_gap = solve_source(
        r"sketch nested
    construction circle Outer, Inner
    constrain
        Outer.center=origin
        Outer.radius=6
        Inner.center=(3,0)
        gap(Outer, Inner, internal)=2
",
    );
    near(circle_gap.geometry.unwrap().circles[1].radius, 1.0);
    let line_gap = r"sketch gap
    point A,B
    construction line AB=A--B
    circle H
    constrain
        A=origin
        B=(8,0)
        H.center.x=4
        H.radius=2
        gap(AB, H, right)=3
";
    near(
        solve_source(line_gap).geometry.unwrap().circles[0].center.y,
        -5.0,
    );
    let opposite = line_gap.replace("right)=3", "left)=-5");
    assert!(!solve_source(&opposite).status.is_feasible());
}

#[test]
fn assignments_fix_entities_without_a_prefix() {
    let source = "sketch pose
    point A, B
    line prefer = A -- B
    circle fix
    constrain
        prefer = (0, 0) -- (5, 0)
        fix = (2, 3) radius 1
";
    let report = solve_source(source);
    let geometry = report.geometry.unwrap();
    near(geometry.points[1].position.x, 5.0);
    near(geometry.circles[0].center.y, 3.0);
    near(geometry.circles[0].radius, 1.0);
    let legacy = source.replace("        prefer =", "        fix prefer =");
    assert!(geomera::parse(&legacy).is_err());
}

#[test]
fn fixed_entities_can_share_a_contact_constraint() {
    let source = r"sketch fixture
    point A,B,P
    construction line AB=A--B
    circle H
    constrain
        AB = (1,-3) -- (1,5)
        H = (3,1) radius 2
        tangent AB H right at P
";
    let report = solve_source(source);
    assert_eq!(
        report.status,
        SolveStatus::Solved,
        "{:?}",
        report.diagnostics
    );
    let geometry = report.geometry.unwrap();
    near(geometry.points[2].position.x, 1.0);
    near(geometry.points[2].position.y, 1.0);
    near(geometry.circles[0].radius, 2.0);
    let conflict = format!("{source}        H.diameter=5\n");
    assert_eq!(solve_source(&conflict).status, SolveStatus::Inconsistent);
}

#[test]
fn rigid_group_rotates_without_distorting_or_reflecting_the_shape() {
    let source = include_str!("../examples/rigid-bracket.geom");
    let floating = source.replace("        A = origin\n        angle(X, AB) = -30\n", "");
    assert_eq!(solve_source(&floating).degrees_of_freedom, Some(3));
    let moved = source.replace("A = origin", "A = (3, -2)");
    let report = solve_source(&moved);
    assert_eq!(
        report.status,
        SolveStatus::Solved,
        "{:?}",
        report.diagnostics
    );
    let geometry = report.geometry.unwrap();
    let cos = 30_f64.to_radians().cos();
    near(geometry.points[1].position.x, 3.0 + 20.0 * cos);
    near(geometry.points[1].position.y, 8.0);
    near(geometry.points[3].position.x, -2.0);
    near(geometry.points[3].position.y, -2.0 + 10.0 * cos);
    near(geometry.circles[0].center.x, 0.5 + 10.0 * cos);
    near(geometry.circles[0].radius, 2.0);
    assert_eq!(geometry.profiles[0].holes.len(), 1);
}

#[test]
fn rigid_groups_validate_members_and_report_their_source_lines() {
    let duplicate = r"sketch duplicate
    point A,B
    line AB=A--B
    constrain
        rigid
            A=(0,0)
            AB.start=(1,0)
";
    let diagnostic = parse(duplicate).unwrap_err();
    assert_eq!(diagnostic.line, Some(7));
    assert!(diagnostic.message.contains("duplicate rigid group point"));

    let empty = "sketch empty\n    point A\n    constrain\n        rigid\n        A=origin\n";
    assert!(
        parse(empty)
            .unwrap_err()
            .message
            .contains("reference point")
    );

    let missing_center = "sketch incomplete\n    point A\n    circle H\n    constrain\n        rigid\n            A=(0,0)\n            H.radius=2\n";
    let diagnostic = parse(missing_center).unwrap_err();
    assert_eq!(diagnostic.line, Some(7));
    assert!(diagnostic.message.contains("H.center"));
}

#[rstest]
#[case("Rail.length <= 20", true)]
#[case("Rail.length <= 8", false)]
#[case("Rail.length <= Rail.length", true)]
#[case("projection(A, B, X) >= 10", true)]
#[case("projection(A, B, X) <= -10", false)]
#[case("Hole.radius <= 2", true)]
#[case("Hole.radius >= 3", false)]
#[case("gap(Rail, Hole, left) >= 3", true)]
#[case("gap(Rail, Hole, left) >= 4", false)]
#[case("right Hole.center of Rail", false)]
#[case("left A of Rail", true)]
fn bounds_use_typed_measurements_and_directed_sides(
    #[case] constraint: &str,
    #[case] feasible: bool,
) {
    let report = solve_source(&format!(
        "sketch bounds
    point A, B
    line Rail = A -- B
    circle Hole
    constrain
        Rail = (0, 0) -- (10, 0)
        Hole = (5, 5) radius 2
        {constraint}"
    ));
    assert_eq!(report.status.is_feasible(), feasible, "{report:?}");
}

#[test]
fn length_range_bounds_do_not_remove_local_freedom() {
    let report = solve_source(
        "sketch range
    param minimum = 12
    point A, B
    line Rail = A -- B
    constrain
        A = origin
        horizontal Rail
        Rail.length >= minimum
        Rail.length <= 20
        prefer B = (15, 0)",
    );
    assert_eq!(report.status, SolveStatus::Underdetermined);
    assert_eq!(report.degrees_of_freedom, Some(1));
    near(report.geometry.unwrap().points[1].position.x, 15.0);
}

#[test]
fn incompatible_constant_length_bounds_are_inconsistent() {
    let report = solve_source(
        "sketch empty_range
    point A, B
    line Rail = A -- B
    constrain
        Rail.length >= 12
        Rail.length <= 8",
    );
    assert_eq!(report.status, SolveStatus::Inconsistent);
}

#[test]
fn a_constant_minimum_line_length_must_remain_positive() {
    let error = parse(
        "sketch invalid\n    point A, B\n    line Rail = A -- B\n    constrain\n        Rail.length >= 0",
    )
    .unwrap_err();
    assert_eq!(error.line, Some(5));
}

#[test]
fn disabled_constraints_keep_their_source_without_affecting_the_solve() {
    let source = "sketch disabled_rows
    grid 5
    point A, B
    line Rail = A -- B
    constrain
        Rail = (0, 0) -- (12, 0)
        disabled Rail.length = 80
        disabled snap B
        disabled A = B
        disabled prefer B = (0, 99)
        disabled rigid
            A = (200, 0)
            B = (300, 0)
    render
        dimension Rail.length above";
    let (sketch, map) = parse_with_source_map(source).unwrap();
    assert!(map.constraints()[1..].iter().all(|row| row.disabled));
    assert!(map.constraints()[4].soft);
    assert!(map.constraint_at(11, 14..14).unwrap().disabled);
    let report = solve(&sketch);
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    let geometry = report.geometry.unwrap();
    near(geometry.points[1].position.x, 12.0);
    assert!(geometry.dimension_annotations[0].driver.is_none());
    #[cfg(feature = "cli")]
    {
        let encoded = serde_json::to_value(&sketch).unwrap();
        assert_eq!(encoded["constraints"][1]["disabled"], true);
        assert!(encoded["constraints"][0].get("disabled").is_none());
    }
}

#[test]
fn changing_disabled_mode_invalidates_the_preview() {
    let value = "sketch toggle
    point A
    constrain
        disabled A = origin";
    let mut preview = geomera::PreviewSolver::default();
    assert_eq!(
        preview.solve(parse(value).unwrap()).status,
        SolveStatus::Underdetermined
    );
    assert_eq!(
        preview
            .solve(parse(&value.replace("disabled ", "")).unwrap())
            .status,
        SolveStatus::Solved
    );
}

#[test]
fn a_disabled_guide_does_not_infer_an_arc_center() {
    let error = parse(
        "sketch incomplete
    point A, B, C, O
    arc Guide = A -- B around O
    arc Part = A -- C
    constrain
        disabled along Part Guide",
    )
    .unwrap_err();
    assert!(error.message.contains("around CENTER"), "{error}");
}

#[rstest]
#[case("angle(Rail, Slope) >= -50 deg", true)]
#[case("angle(Rail, Slope) <= -40 deg", true)]
#[case("angle(Rail, Slope) <= -50 deg", false)]
#[case("angle(Rail, Slope, A) >= -50 deg", true)]
#[case("angle(Rail, Slope, A) >= -40 deg", false)]
#[case("angle(Rail, Slope, B) <= 30 deg", false)]
fn angle_bounds_respect_signed_direction_and_contact(
    #[case] constraint: &str,
    #[case] feasible: bool,
) {
    let source = format!(
        "sketch angle_range
    point A, B, C
    line Rail = A -- B
    line Slope = A -- C
    constrain
        A = origin
        B = (10, 0)
        C = (5, 5)
        {constraint}"
    );
    let report = solve_source(&source);
    assert_eq!(report.status.is_feasible(), feasible, "{report:?}");
}

#[rstest]
#[case("angle(X, Rail) >= 181")]
#[case("angle(X, Rail) <= -180")]
#[case("angle(X, Rail) >= 30\n        angle(X, Rail) <= 20")]
#[case("angle(X, Rail) = -180\n        angle(X, Rail) <= 0")]
fn impossible_shortest_turn_ranges_are_inconsistent(#[case] bounds: &str) {
    let report = solve_source(&format!(
        "sketch impossible_turn
    point A, B
    line Rail = A -- B
    constrain
        {bounds}"
    ));
    assert_eq!(report.status, SolveStatus::Inconsistent);
    assert!(report.diagnostics[0].line.is_some());
}

#[rstest]
#[case("(2, 2) -- (7, 7)", true)]
#[case("(-2, -2) -- (14, 14)", true)]
#[case("(14, 14) -- (7, 7)", true)]
#[case("(2, 3) -- (7, 7)", false)]
fn guided_line_can_trim_or_extend_in_endpoint_order(#[case] span: &str, #[case] feasible: bool) {
    let source = format!(
        "sketch span
    point A, B, P, Q
    line Edge = Guide from P to Q
    construction line Guide = A -- B
    constrain
        Guide = (0, 0) -- (10, 10)
        Edge = {span}"
    );
    let (sketch, map) = parse_with_source_map(&source).unwrap();
    assert_eq!(
        map.constraints()[0].entities,
        [SourceEntity::Line(1), SourceEntity::Line(0)]
    );
    assert_eq!(solve(&sketch).status.is_feasible(), feasible);
    assert!(parse(&source.replace("= Guide from", "= Edge from")).is_err());
}
