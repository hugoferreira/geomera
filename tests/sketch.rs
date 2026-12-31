use geomera::{BRACKET, LineStyle, SolveStatus, parse, render_dxf, render_svg, solve};

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
}

#[test]
fn solves_all_sampled_bracket_branches_with_a_hole() {
    let report = solve(&parse(BRACKET).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    assert_eq!(report.degrees_of_freedom, Some(0));
    assert_eq!(report.alternatives.len(), 3);
    for geometry in report.geometry.iter().chain(&report.alternatives) {
        let p = |i: usize| geometry.points[i].position;
        near(p(0).x, 0.0);
        near(p(0).y, 0.0);
        near(p(1).x.abs(), 80.0);
        near(p(2).y.abs(), 40.0);
        near(geometry.circles[0].center.x, p(2).x / 2.0);
        near(geometry.circles[0].center.y, p(2).y / 2.0);
        near(geometry.circles[0].radius, 5.0);
        assert_eq!(geometry.profiles.len(), 1);
        assert_eq!(geometry.profiles[0].holes.len(), 1);
        let svg = render_svg(geometry);
        assert_eq!(svg.matches("<line id=").count(), 4);
        assert!(svg.contains("Ø10 mm"));
        let dxf = render_dxf(geometry);
        assert_eq!(
            dxf.matches("\nLINE\n100\nAcDbEntity\n8\nSKETCH\n").count(),
            4
        );
        assert_eq!(dxf.matches("\nCIRCLE\n").count(), 1);
    }
}

#[test]
fn distinguishes_direct_conflicts_from_a_failed_numeric_search() {
    let conflict = BRACKET.replace("length AB = 80", "length AB = 80\n        length AB >= 81");
    let report = solve(&parse(&conflict).unwrap());
    assert_eq!(report.status, SolveStatus::Inconsistent);
    assert!(report.geometry.is_none());
    assert_eq!(report.max_residual, None);
    assert_eq!(report.diagnostics[0].line, Some(16));

    let unresolved = BRACKET.replace("A = origin", "A = origin\n        B = (80, 1)");
    let report = solve(&parse(&unresolved).unwrap());
    assert_eq!(report.status, SolveStatus::Unresolved);
    assert!(report.max_residual.unwrap() > 0.0);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "residual")
    );
}

#[test]
fn preferences_preserve_hard_constraints_and_do_not_remove_freedom() {
    let source = "sketch beam\n    point A, B\n    line AB=A--B\n    constrain\n        A=origin\n        horizontal AB\n        length AB>=8\n        prefer B=(2,0)\n";
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Underdetermined);
    assert_eq!(report.degrees_of_freedom, Some(1));
    let geometry = report.geometry.unwrap();
    near(geometry.points[0].position.x, 0.0);
    near(geometry.points[1].position.x, 8.0);
    near(geometry.points[1].position.y, 0.0);
}

#[test]
fn hidden_construction_constrains_geometry_without_entering_profiles() {
    let source = BRACKET.replace("circle H", "circle H\n    construction line AC = A -- C");
    let report = solve(&parse(&source).unwrap());
    let geometry = report.geometry.unwrap();
    assert_eq!(geometry.profiles.len(), 1);
    assert!(!render_svg(&geometry).contains("id=\"AC\""));
    let shown = source.replace("construction off", "construction on");
    let report = solve(&parse(&shown).unwrap());
    let geometry = report.geometry.unwrap();
    assert_eq!(geometry.profiles.len(), 1);
    assert!(render_svg(&geometry).contains("id=\"AC\""));
    assert!(render_dxf(&geometry).contains("\nCONSTRUCTION\n100\nAcDbLine\n"));
}

#[test]
fn dashed_lines_keep_their_profile_and_construction_behavior() {
    let source = BRACKET
        .replace("A -- B", "A---B")
        .replace("circle H", "construction line AC = A --- C\n    circle H");
    let report = solve(&parse(&source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    let geometry = report.geometry.unwrap();
    assert_eq!(geometry.lines[0].style, LineStyle::Dashed);
    assert!(!geometry.lines[0].construction);
    assert_eq!(geometry.lines[1].style, LineStyle::Default);
    assert!(geometry.lines[4].construction);
    assert_eq!(geometry.profiles.len(), 1);
    assert_eq!(geometry.profiles[0].holes.len(), 1);

    let svg = render_svg(&geometry);
    let line = |id| svg.lines().find(|line| line.starts_with(id)).unwrap();
    assert!(line("<line id=\"AB\"").contains("stroke-dasharray"));
    assert!(!line("<line id=\"BC\"").contains("stroke-dasharray"));
    assert!(!svg.contains("id=\"AC\""));
    let dxf = render_dxf(&geometry);
    assert!(dxf.contains(
        "\nLTYPE\n100\nAcDbSymbolTableRecord\n100\nAcDbLinetypeTableRecord\n2\nDASHED\n"
    ));
    assert_eq!(
        dxf.matches("\n8\nSKETCH\n6\nDASHED\n100\nAcDbLine\n")
            .count(),
        1
    );
}

#[test]
fn reports_redundant_constraints_and_source_locations() {
    let source = BRACKET.replace("horizontal AB", "horizontal AB\n        horizontal AB");
    let report = solve(&parse(&source).unwrap());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "redundant" && diagnostic.line == Some(12))
    );

    let source = BRACKET.replace("horizontal AB", "horizontal H");
    let diagnostic = parse(&source).unwrap_err();
    assert_eq!(diagnostic.line, Some(11));
    assert_eq!(diagnostic.code, "invalid_source");
}

#[test]
fn distinguishes_arc_branch_selection_from_local_dependence() {
    let selector = "        angle ArcGuide KeptArc at ArcStart = 0\n";
    let source = include_str!("../examples/trim-with-guides.geom")
        .replace(
            "arc KeptArc = ArcStart -- ArcCut",
            "arc KeptArc = ArcStart -- ArcCut around Center",
        )
        .replace("        along KeptArc ArcGuide\n", selector);
    let selector_line = source
        .lines()
        .position(|line| line == selector.trim_end())
        .unwrap()
        + 1;
    let incidence_line = source
        .lines()
        .position(|line| line.trim() == "point ArcCut = intersection(ArcGuide, ArcCutter)")
        .unwrap()
        + 1;
    let sketch = parse(&source).unwrap();
    let mut preview = geomera::PreviewSolver::default();
    let report = preview.solve(sketch);
    assert_eq!(report.status, SolveStatus::Solved);
    assert_eq!(report.degrees_of_freedom, Some(0));
    assert!(report.alternatives.is_empty());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|item| { item.code == "branch_selection" && item.line == Some(selector_line) })
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|item| { item.code == "locally_dependent" && item.line == Some(incidence_line) })
    );
    assert!(
        report
            .diagnostics
            .iter()
            .all(|item| item.code != "redundant")
    );

    let shifted = preview.solve(parse(&format!("# comment\n{source}")).unwrap());
    assert!(
        shifted.diagnostics.iter().any(|item| {
            item.code == "branch_selection" && item.line == Some(selector_line + 1)
        })
    );

    let unrestricted = solve(&parse(&source.replace(selector, "")).unwrap());
    assert_eq!(unrestricted.degrees_of_freedom, report.degrees_of_freedom);
    assert_eq!(unrestricted.alternatives.len(), 1);

    let separately_fixed = solve(
        &parse(&source.replace(
            selector,
            &format!("{selector}        KeptArc.sweep = -120\n"),
        ))
        .unwrap(),
    );
    assert_eq!(separately_fixed.status, SolveStatus::Solved);
    assert!(
        separately_fixed
            .diagnostics
            .iter()
            .all(|item| item.code != "branch_selection")
    );
}

#[test]
fn recognizes_a_sweep_selector_with_coupled_geometry() {
    let source = include_str!("fixtures/drag/coupled_mixed.geom");
    let sweep = "        Cap.sweep = -180\n";
    let sweep_line = source
        .lines()
        .position(|line| line == sweep.trim_end())
        .unwrap()
        + 1;
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    assert_eq!(report.degrees_of_freedom, Some(0));
    assert!(report.alternatives.is_empty());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|item| { item.line == Some(sweep_line) && item.code == "branch_selection" })
    );

    let unrestricted = solve(&parse(&source.replace(sweep, "")).unwrap());
    assert_eq!(unrestricted.degrees_of_freedom, Some(0));
    assert_eq!(unrestricted.alternatives.len(), 1);

    let pinned_midpoint = source.replace(
        "        W = midpoint(Cap)\n",
        "        W = midpoint(Cap)\n        W = (6, 2)\n",
    );
    let report = solve(&parse(&pinned_midpoint).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|item| { item.line == Some(sweep_line) && item.code == "locally_dependent" })
    );
}

#[test]
fn rejects_touching_loops_and_keeps_nested_islands() {
    let initial = "sketch nested\n    point O, P\n    circle Outer, Hole, Island\n    constrain\n        O=origin\n        P=(3,0)\n        Outer.center=O\n        Hole.center=O\n        Island.center=O\n        Outer.diameter=10\n        Hole.diameter=6\n        Island.diameter=2\n";
    let report = solve(&parse(initial).unwrap());
    let geometry = report.geometry.unwrap();
    assert_eq!(geometry.profiles.len(), 2);
    assert_eq!(geometry.profiles[0].holes.len(), 1);
    assert!(geometry.profiles[1].holes.is_empty());

    let touching = initial.replace("Hole.center=O", "Hole.center=P");
    let report = solve(&parse(&touching).unwrap());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "intersecting_profiles")
    );
    assert!(report.geometry.unwrap().profiles.is_empty());
}

#[test]
fn visible_points_survive_when_their_only_line_is_hidden() {
    let source = "sketch guides\n    point A\n    construction point B\n    construction line AB=A--B\n    constrain\n        A=origin\n        B=(5,0)\n";
    let report = solve(&parse(source).unwrap());
    let geometry = report.geometry.unwrap();
    let svg = render_svg(&geometry);
    assert!(svg.contains("id=\"A\""));
    assert!(!svg.contains("id=\"AB\""));
    assert!(!svg.contains("id=\"B\""));
}
