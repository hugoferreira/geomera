use geomera::{SolveStatus, parse, render_svg, solve};
use std::{fs, path::Path};

#[test]
fn every_gallery_sketch_solves_and_has_a_preview() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let gallery = fs::read_to_string(dir.join("README.md")).unwrap();
    for entry in fs::read_dir(&dir).unwrap() {
        let sketch = entry.unwrap().path();
        if sketch
            .extension()
            .is_none_or(|extension| extension != "geom")
        {
            continue;
        }
        let filename = sketch.file_name().unwrap().to_str().unwrap();
        let preview = format!(
            "previews/{}.svg",
            sketch.file_stem().unwrap().to_str().unwrap()
        );
        assert!(
            gallery.contains(&format!("]({filename})")),
            "{filename} missing from gallery"
        );
        assert!(gallery.contains(&preview), "{preview} missing from gallery");
        assert!(
            fs::read_to_string(dir.join(&preview))
                .unwrap()
                .starts_with("<svg ")
        );

        let source = fs::read_to_string(&sketch).unwrap();
        let ir = parse(&source).unwrap_or_else(|error| panic!("{filename}: {error}"));
        let report = solve(&ir);
        let (status, degrees) = if filename == "drag-point.geom" {
            (SolveStatus::Underdetermined, 1)
        } else {
            (SolveStatus::Solved, 0)
        };
        assert_eq!(
            report.status, status,
            "{filename}: {:?}",
            report.diagnostics
        );
        assert_eq!(report.degrees_of_freedom, Some(degrees), "{filename}");
        let svg = render_svg(&report.geometry.unwrap());
        assert!(svg.starts_with("<svg "), "{filename} did not render");
    }
}
