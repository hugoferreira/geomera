//! Drawing export interfaces and shared geometry tolerances.
mod dxf;
mod svg;

use crate::dimensions::estimated_label;
use crate::{Bounds, Diagnostic, Geometry, Position, SolvedCurve, dimension_drawings};
pub use dxf::{render_dxf, render_dxf_with_diagnostics};
pub use svg::{render_svg, render_svg_with_diagnostics};

/// A drawing export with diagnostics from placing its annotations.
pub struct DrawingExport {
    pub data: String,
    pub diagnostics: Vec<Diagnostic>,
}

/// Place dimension labels using the requested text height in sketch units.
pub fn dimensions(geometry: &Geometry, text_height: f64) -> Vec<(Position, String)> {
    dimension_drawings(geometry, text_height, |label| {
        estimated_label(label, text_height)
    })
    .into_iter()
    .map(|dimension| (dimension.anchor, dimension.label))
    .collect()
}

fn drawing_size(bounds: Bounds) -> f64 {
    let span = bounds.max.minus(bounds.min);
    span.x.max(span.y).max(1e-6)
}

fn curve_export_tolerance(curve: &SolvedCurve) -> f64 {
    let bounds = curve.bounds();
    bounds.max.minus(bounds.min).norm() * 1e-6
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CurveShape, parse, solve};
    use std::f64::consts::{FRAC_PI_2, TAU};

    fn ellipse_geometry() -> Geometry {
        let sketch = parse(
            "sketch outlines\n    point A, B\n    constrain\n        A = (3, 8)\n        B = (5, 4)",
        )
        .unwrap();
        let mut geometry = solve(&sketch).geometry.unwrap();
        geometry.curves = vec![
            SolvedCurve {
                name: "Full".into(),
                construction: false,
                endpoints: None,
                shape: CurveShape::Ellipse {
                    center: Position::new(3.0, 4.0),
                    major: Position::new(0.0, 4.0),
                    minor: Position::new(-2.0, 0.0),
                    start: 0.0,
                    sweep: TAU,
                },
            },
            SolvedCurve {
                name: "Quarter".into(),
                construction: true,
                endpoints: Some([0, 1]),
                shape: CurveShape::Ellipse {
                    center: Position::new(3.0, 4.0),
                    major: Position::new(0.0, 4.0),
                    minor: Position::new(-2.0, 0.0),
                    start: 0.0,
                    sweep: -FRAC_PI_2,
                },
            },
        ];
        geometry
    }

    #[test]
    fn svg_emits_native_full_and_trimmed_ellipses_with_rotated_axes() {
        let mut geometry = ellipse_geometry();
        let hidden = render_svg(&geometry);
        assert!(hidden.contains("<ellipse id=\"Full\""));
        assert!(!hidden.contains("id=\"Quarter\""));
        geometry.render.construction = true;
        let svg = render_svg(&geometry);
        assert!(
            svg.contains("cx=\"3\" cy=\"-4\" rx=\"4\" ry=\"2\" transform=\"rotate(-90 3 -4)\"",)
        );
        assert!(svg.contains("<path id=\"Quarter\" d=\"M 3 -8 A 4 2 -90 0 1 5 -4"));
    }

    #[test]
    fn dxf_preserves_a_clockwise_ellipse_trim_using_the_extrusion() {
        let mut geometry = ellipse_geometry();
        geometry.render.construction = true;
        let dxf = render_dxf(&geometry);
        let fields: Vec<_> = dxf
            .lines()
            .collect::<Vec<_>>()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[code, value]| (code, value))
            .collect();
        let ellipses: Vec<_> = fields
            .split(|(code, _)| *code == "0")
            .filter(|entity| entity.contains(&("100", "AcDbEllipse")))
            .collect();
        assert_eq!(ellipses.len(), 2);
        let value = |index: usize, code| {
            ellipses[index]
                .iter()
                .find_map(|&(field, value)| (field == code).then_some(value))
                .unwrap()
        };
        assert_eq!(value(0, "11"), "0");
        assert_eq!(value(0, "21"), "4");
        assert_eq!(value(0, "40"), "0.5");
        assert_eq!(value(0, "42").parse::<f64>().unwrap(), TAU);
        assert_eq!(value(1, "8"), "CONSTRUCTION");
        assert_eq!(value(1, "230"), "-1");
        assert_eq!(value(1, "41").parse::<f64>().unwrap(), 0.0);
        assert_eq!(value(1, "42").parse::<f64>().unwrap(), FRAC_PI_2);
    }

    #[test]
    fn svg_and_dxf_keep_parabolic_and_hyperbolic_trims_distinct() {
        let mut geometry = ellipse_geometry();
        let endpoint = 1.0_f64.asinh();
        geometry.curves = vec![
            SolvedCurve {
                name: "Parabolic".into(),
                construction: false,
                endpoints: Some([0, 1]),
                shape: CurveShape::Parabola {
                    vertex: Position::new(0.0, 0.0),
                    tangent: Position::new(1.0, 0.0),
                    quadratic: Position::new(0.0, 0.25),
                    start: -2.0,
                    end: 2.0,
                },
            },
            SolvedCurve {
                name: "Hyperbolic".into(),
                construction: false,
                endpoints: Some([0, 1]),
                shape: CurveShape::Hyperbola {
                    center: Position::new(0.0, 0.0),
                    transverse: Position::new(3.0, 0.0),
                    conjugate: Position::new(0.0, 2.0),
                    start: -endpoint,
                    end: endpoint,
                },
            },
        ];
        let svg = render_svg(&geometry);
        assert!(svg.contains("<path id=\"Parabolic\" d=\"M -2 -1 Q 0 1 2 -1\"/>"));
        let hyperbola = svg
            .lines()
            .find(|line| line.starts_with("<path id=\"Hyperbolic\""))
            .unwrap();
        let bound = hyperbola
            .split_once("data-maximum-chord-error=\"")
            .unwrap()
            .1
            .split_once('"')
            .unwrap()
            .0
            .parse::<f64>()
            .unwrap();
        assert!(bound > 0.0 && bound <= curve_export_tolerance(&geometry.curves[1]));
        assert!(hyperbola.contains(" L "));

        let dxf = render_dxf_with_diagnostics(&geometry);
        assert!(dxf.diagnostics.is_empty());
        let read_fields = |entity: &str| {
            entity
                .lines()
                .collect::<Vec<_>>()
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&[code, value]| (code.to_owned(), value.parse::<f64>().ok()))
                .collect::<Vec<_>>()
        };
        let splines: Vec<_> = dxf
            .data
            .split("0\nSPLINE\n")
            .skip(1)
            .map(read_fields)
            .collect();
        assert_eq!(splines.len(), 2);
        for (index, fields) in splines.iter().enumerate() {
            let values = |code: &str| {
                fields
                    .iter()
                    .filter_map(|(field, value)| if field == code { *value } else { None })
                    .collect::<Vec<_>>()
            };
            assert_eq!(values("71"), [2.0]);
            assert_eq!(values("40"), [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
            assert_eq!(values("73"), [3.0]);
            if index == 0 {
                assert_eq!(values("70"), [8.0]);
                assert!(values("41").is_empty());
            } else {
                assert_eq!(values("70"), [12.0]);
                let [first, middle, last] = values("41").try_into().unwrap();
                assert_eq!([first, last], [1.0; 2]);
                assert!((middle - 2.0_f64.sqrt()).abs() < 1e-12);
                assert!((values("10")[1] - 3.0 / 2.0_f64.sqrt()).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn polynomial_spline_svg_preserves_exact_bezier_spans_and_trim_direction() {
        let mut geometry = ellipse_geometry();
        geometry.curves = vec![
            SolvedCurve {
                name: "ReverseCubic".into(),
                construction: false,
                endpoints: Some([0, 1]),
                shape: CurveShape::Spline {
                    degree: 3,
                    controls: vec![
                        Position::new(0.0, 0.0),
                        Position::new(1.0, 3.0),
                        Position::new(2.0, 3.0),
                        Position::new(3.0, 0.0),
                    ],
                    weights: vec![1.0; 4],
                    knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
                    start: 0.75,
                    end: 0.25,
                },
            },
            SolvedCurve {
                name: "TwoSpans".into(),
                construction: false,
                endpoints: Some([0, 1]),
                shape: CurveShape::Spline {
                    degree: 2,
                    controls: vec![
                        Position::new(-4.0, 0.0),
                        Position::new(-3.0, 1.0),
                        Position::new(-2.0, 1.0),
                        Position::new(-1.0, 0.0),
                    ],
                    weights: vec![1.0; 4],
                    knots: vec![0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0],
                    start: 0.0,
                    end: 1.0,
                },
            },
        ];
        let svg = render_svg(&geometry);
        let reversed = svg
            .lines()
            .find(|line| line.starts_with("<path id=\"ReverseCubic\""))
            .unwrap();
        let path = reversed
            .split_once(" d=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        assert_eq!(path.matches(" C ").count(), 1);
        let coords: Vec<f64> = path
            .split_ascii_whitespace()
            .filter_map(|token| token.parse().ok())
            .collect();
        assert_eq!(coords.len(), 8);
        for (actual, endpoint) in [
            (coords[0], 2.25),
            (coords[1], -1.6875),
            (coords[6], 0.75),
            (coords[7], -1.6875),
        ] {
            assert!((actual - endpoint).abs() < 1e-12);
        }
        let spans = svg
            .lines()
            .find(|line| line.starts_with("<path id=\"TwoSpans\""))
            .unwrap();
        assert_eq!(spans.matches(" Q ").count(), 2);
        assert_eq!(spans.matches('M').count(), 1);

        let dxf = render_dxf_with_diagnostics(&geometry);
        assert!(dxf.diagnostics.is_empty());
        let first = dxf.data.split("0\nSPLINE\n").nth(1).unwrap();
        assert!(first.contains("71\n3\n72\n8\n73\n4\n"));
        let x = first
            .lines()
            .collect::<Vec<_>>()
            .as_chunks::<2>()
            .0
            .iter()
            .filter_map(|&[code, value]| (code == "10").then_some(value))
            .map(|value| value.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(x.len(), 4);
        for (actual, expected) in x.into_iter().zip([2.25, 1.75, 1.25, 0.75]) {
            assert!((actual - expected).abs() < 1e-12);
        }
    }

    #[test]
    fn rational_spline_svg_has_a_chord_bound_and_dxf_preserves_knot_weights() {
        let mut geometry = ellipse_geometry();
        let middle_weight = 2.0_f64.sqrt().recip();
        geometry.curves = vec![SolvedCurve {
            name: "Rational".into(),
            construction: false,
            endpoints: Some([0, 1]),
            shape: CurveShape::Spline {
                degree: 2,
                controls: vec![
                    Position::new(2.0, 0.0),
                    Position::new(2.0, 2.0),
                    Position::new(0.0, 2.0),
                ],
                weights: vec![1.0, middle_weight, 1.0],
                knots: vec![2.0, 2.0, 2.0, 4.0, 4.0, 4.0],
                start: 2.0,
                end: 4.0,
            },
        }];
        let svg = render_svg(&geometry);
        let path = svg
            .lines()
            .find(|line| line.starts_with("<path id=\"Rational\""))
            .unwrap();
        assert!(path.contains(" data-maximum-chord-error=\""));
        assert!(path.contains(" L "));
        assert!(!path.contains(" Q "));

        let dxf = render_dxf_with_diagnostics(&geometry);
        assert!(dxf.diagnostics.is_empty());
        let spline = dxf.data.split("0\nSPLINE\n").nth(1).unwrap();
        assert!(spline.contains("70\n12\n71\n2\n72\n6\n73\n3\n"));
        assert!(spline.contains("40\n2\n40\n2\n40\n2\n40\n4\n40\n4\n40\n4\n"));
        assert!(spline.contains(&format!("41\n1\n41\n{middle_weight}\n41\n1\n")));
    }
}
