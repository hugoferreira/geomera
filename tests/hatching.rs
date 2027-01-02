#[path = "support/arc_sector.rs"]
mod arc_sector;
mod support;

use geomera::{hatch_strokes, parse, render_dxf, render_svg};
use rstest::rstest;
use support::{solve_source, solved};

const SECTION: &str = include_str!("../examples/section-hatching.geom");

fn unmarked_section() -> &'static str {
    SECTION.split_once("    render\n").unwrap().0
}

fn section_with_hatches(rows: &[&str]) -> String {
    let rows = rows.join("\n        ");
    format!("{}    render\n        {rows}", unmarked_section())
}

#[test]
fn hatching_clips_to_concave_outline_and_holes_without_changing_solved_geometry() {
    let plain = solve_source(unmarked_section());
    let marked = solve_source(&section_with_hatches(&["hatch Base angle 0 spacing 2"]));
    assert_eq!(marked.status, plain.status);
    assert_eq!(marked.degrees_of_freedom, plain.degrees_of_freedom);
    let geometry = marked.geometry.unwrap();
    let plain_geometry = plain.geometry.unwrap();
    let mut without_hatches = geometry.clone();
    without_hatches.hatch_regions.clear();
    assert_eq!(render_svg(&without_hatches), render_svg(&plain_geometry));
    assert_eq!(geometry.profiles.len(), plain_geometry.profiles.len());
    for (marked, plain) in geometry.profiles.iter().zip(&plain_geometry.profiles) {
        assert_eq!(marked.holes.len(), plain.holes.len());
    }

    let strokes = hatch_strokes(&geometry, 0.0);
    assert!(!strokes.is_empty());
    let mut has_bore_row = false;
    let mut has_recess_row = false;
    for [a, b] in &strokes {
        let y = a.y;
        assert_eq!(y, b.y);
        assert!(a.x > -1e-6 && b.x < 28.0 + 1e-6 && a.x < b.x);
        if y == 7.0 || y == 9.0 {
            has_bore_row = true;
            let half_width = 15.0_f64.sqrt();
            assert!(b.x <= 8.0 - half_width + 1e-6 || a.x >= 8.0 + half_width - 1e-6);
        }
        if y >= 15.0 {
            has_recess_row = true;
            assert!(b.x <= 12.0 + 1e-6 || a.x >= 20.0 - 1e-6);
        }
    }
    assert!(has_bore_row && has_recess_row);
    assert!(hatch_strokes(&geometry, 2.1).is_empty());
    let both = solve_source(&section_with_hatches(&[
        "hatch Base angle 0",
        "hatch Island angle 0 spacing 1",
    ]));
    let strokes = hatch_strokes(&both.geometry.unwrap(), 0.0);
    assert!(strokes.iter().any(|[a, b]| a.x > 7.0 && b.x < 9.0));
}

#[test]
fn a_scanline_along_the_recess_edge_draws_only_the_remaining_material() {
    let marked = solve_source(&section_with_hatches(&["hatch Base angle 0 spacing 4"]));
    let geometry = marked.geometry.unwrap();
    let strokes = hatch_strokes(&geometry, 0.0);
    let edge_row: Vec<_> = strokes.iter().filter(|[a, _]| a.y == 14.0).collect();
    assert_eq!(edge_row.len(), 2);
    assert!((edge_row[0][1].x - 12.0).abs() < 1e-6);
    assert!((edge_row[1][0].x - 20.0).abs() < 1e-6);
}

#[rstest]
#[case(-90, (6, 6))]
#[case(270, (0, 0))]
fn signed_arc_boundaries_clip_hatch_strokes(#[case] sweep: i32, #[case] hole: (i32, i32)) {
    let (x, y) = hole;
    let source = arc_sector::source(sweep, hole);
    let geometry = solved(&format!(
        "{source}    render\n        hatch Rim angle 0 spacing 2"
    ));
    let strokes = hatch_strokes(&geometry, 0.0);
    assert!(!strokes.is_empty());
    for [a, b] in strokes {
        for point in [a, b] {
            assert!(point.x.hypot(point.y) <= 10.0 + 1e-6);
            if sweep < 0 {
                assert!(point.x + point.y >= 10.0 - 1e-6);
            } else {
                assert!(point.x + point.y <= 10.0 + 1e-6);
            }
        }
        let middle = (a.x + b.x) / 2.0;
        assert!((middle - f64::from(x)).hypot(a.y - f64::from(y)) >= 1.0 - 1e-6);
    }
}

#[test]
fn hatch_rows_accept_forward_keyword_names_and_coalesce_equivalent_specs() {
    let source = "sketch names
    units cm
    render
        hatch angle spacing .2 angle -135
        hatch angle
        hatch spacing angle +0.1
        hatch spacing angle 180.1
    circle angle, spacing
    constrain
        angle = (0, 0) radius 1
        spacing = (4, 0) radius 1
";
    let markup = solve_source(source);
    assert!(markup.diagnostics.is_empty(), "{:?}", markup.diagnostics);
    let geometry = markup.geometry.unwrap();
    assert_eq!(geometry.hatch_regions.len(), 2);
    assert_eq!(geometry.hatch_regions[0].angle, 45.0);
    assert_eq!(geometry.hatch_regions[1].angle, 0.1);
    assert!(
        geometry
            .hatch_regions
            .iter()
            .all(|region| region.spacing == 0.2)
    );
    let svg = render_svg(&geometry);
    let (hatch, outlines) = svg.split_once("</g>").unwrap();
    assert!(hatch.contains("class=\"hatching\"") && outlines.contains("<circle"));
    let dxf = render_dxf(&geometry);
    assert_eq!(
        dxf.matches("0\nLINE\n100\nAcDbEntity\n8\nHATCHING\n")
            .count(),
        hatch_strokes(&geometry, 0.0).len()
    );
}

#[rstest]
#[case("hatch Base angle --", "expected a number or parameter")]
#[case("hatch Base angle -+", "expected a number or parameter")]
#[case("hatch Base spacing ---2", "positive")]
#[case("hatch Base spacing -2", "positive")]
#[case("hatch Base angle 1 angle 2", "duplicate hatch angle")]
#[case("hatch Base 1", "optional hatch angle or spacing")]
#[case("hatch A", "declared line, arc or circle")]
fn invalid_hatch_rows_get_source_diagnostics(#[case] row: &str, #[case] message: &str) {
    let source = section_with_hatches(&[row]);
    let diagnostic = parse(&source).unwrap_err();
    assert_eq!(diagnostic.line, Some(source.lines().count()));
    assert!(diagnostic.message.contains(message), "{diagnostic}");
}

#[test]
fn hatch_options_have_the_same_unary_signs_as_other_scalars() {
    let literal = section_with_hatches(&["hatch Base angle -30 spacing 2"]);
    let expression = section_with_hatches(&["hatch Base angle -+30 spacing --2"]);
    let drawing = |source| geomera::render_svg(&solve_source(source).geometry.unwrap());
    assert_eq!(drawing(&literal), drawing(&expression));
}

#[test]
fn failed_hatch_selections_keep_the_solved_sketch_available() {
    let source = format!(
        "{}    point P, Q\n    line Open = P -- Q
    constrain
        P = (0, -4)
        Q = (10, -4)
    render
        hatch Bore
        hatch Open
        hatch Base spacing 1
        hatch Right spacing 3
        hatch Island spacing .000001
",
        unmarked_section()
    );
    let annotated = solve_source(&source);
    assert!(annotated.status.is_feasible());
    assert!(annotated.geometry.unwrap().hatch_regions.is_empty());
    let hatch_diagnostics: Vec<_> = annotated
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code.starts_with("hatch_"))
        .collect();
    assert_eq!(hatch_diagnostics.len(), 4);
    assert!(hatch_diagnostics[0].message.contains("hole"));
    assert!(hatch_diagnostics[1].message.contains("closed material"));
    assert_eq!(hatch_diagnostics[2].code, "hatch_conflict");
    assert_eq!(hatch_diagnostics[3].code, "hatch_density");
}
