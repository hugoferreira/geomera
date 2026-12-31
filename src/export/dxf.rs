//! DXF drawing export with native CAD entities and layers.
use super::{DrawingExport, curve_export_tolerance, drawing_size};
use crate::dimensions::{estimated_label, layout_dimensions};
use crate::presentation::{visible_arcs, visible_curves};
use crate::{
    CurveShape, DimensionArc, DimensionLayout, Geometry, LineStyle, Position, Units,
    cutting_plane_drawings, diagnostic, drafting_segments, hatch_strokes, isolated_point_mask,
    view_bounds,
};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::fmt::Write as _;

pub fn render_dxf(geometry: &Geometry) -> String {
    render_dxf_with_diagnostics(geometry).data
}

pub fn render_dxf_with_diagnostics(geometry: &Geometry) -> DrawingExport {
    let units = match geometry.units {
        Units::In => 1,
        Units::Mm => 4,
        Units::Cm => 5,
        Units::M => 6,
    };
    let measurement = u8::from(geometry.units != Units::In);
    let mut dxf = format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n{units}\n9\n$MEASUREMENT\n70\n{measurement}\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n"
    );
    let size = drawing_size(view_bounds(geometry));
    let visible_lines = geometry
        .lines
        .iter()
        .filter(|line| geometry.render.construction || !line.construction);
    if visible_lines
        .clone()
        .any(|line| line.style == LineStyle::Dashed)
        || visible_arcs(geometry).any(|arc| arc.style == LineStyle::Dashed)
    {
        let stroke = size * 0.003;
        let (dash, gap) = (5.0 * stroke, 4.0 * stroke);
        dxf.push_str("0\nTABLE\n2\nLTYPE\n100\nAcDbSymbolTable\n70\n2\n");
        dxf.push_str("0\nLTYPE\n100\nAcDbSymbolTableRecord\n100\nAcDbLinetypeTableRecord\n2\nCONTINUOUS\n70\n0\n3\nSolid line\n72\n65\n73\n0\n40\n0\n");
        writeln!(dxf, "0\nLTYPE\n100\nAcDbSymbolTableRecord\n100\nAcDbLinetypeTableRecord\n2\nDASHED\n70\n0\n3\nDashed line\n72\n65\n73\n2\n40\n{}\n49\n{dash}\n74\n0\n49\n{}\n74\n0\n0\nENDTAB", dash + gap, -gap).unwrap();
    }
    let hatches = hatch_strokes(geometry, 0.0);
    let drafting = drafting_segments(geometry, size / 10.0);
    let height = size * 0.028;
    let cuts: Vec<_> =
        cutting_plane_drawings(geometry, height, |label| estimated_label(label, height)).collect();
    let layers = [
        ("SKETCH", 7),
        ("CONSTRUCTION", 8),
        ("DIMENSIONS", 3),
        ("HATCHING", 8),
        ("DRAFTING", 8),
        ("CUTTING_PLANES", 8),
    ];
    let count = 3
        + usize::from(!hatches.is_empty())
        + usize::from(!drafting.is_empty())
        + usize::from(!cuts.is_empty());
    writeln!(dxf, "0\nTABLE\n2\nLAYER\n70\n{count}").unwrap();
    for (layer, color) in layers.into_iter().filter(|(layer, _)| match *layer {
        "HATCHING" => !hatches.is_empty(),
        "DRAFTING" => !drafting.is_empty(),
        "CUTTING_PLANES" => !cuts.is_empty(),
        _ => true,
    }) {
        writeln!(dxf, "0\nLAYER\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n2\n{layer}\n70\n0\n62\n{color}\n6\nCONTINUOUS").unwrap();
    }
    dxf.push_str("0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    let write_arc = |dxf: &mut String, arc: DimensionArc, layer, style| {
        write_entity(dxf, "ARC", "AcDbCircle", layer, style);
        dxf_coordinates(dxf, arc.center, 10);
        let end = arc.start + arc.sweep;
        // DXF traverses counterclockwise around +Z.
        let (start, end) = if arc.sweep < 0.0 {
            (end, arc.start)
        } else {
            (arc.start, end)
        };
        let degrees = |angle: f64| angle.to_degrees().rem_euclid(360.0);
        writeln!(
            dxf,
            "40\n{}\n100\nAcDbArc\n50\n{}\n51\n{}",
            arc.radius,
            degrees(start),
            degrees(end)
        )
        .unwrap();
    };
    let layer = |construction| {
        if construction {
            "CONSTRUCTION"
        } else {
            "SKETCH"
        }
    };
    let write_label = |dxf: &mut String, layer, anchor, label: &str| {
        write_entity(dxf, "TEXT", "AcDbText", layer, LineStyle::Default);
        dxf_coordinates(dxf, anchor, 10);
        writeln!(
            dxf,
            "40\n{height}\n1\n{}\n72\n1",
            label.replace('Ø', "%%c").replace('°', "%%d")
        )
        .unwrap();
        dxf_coordinates(dxf, anchor, 11);
        dxf.push_str("100\nAcDbText\n73\n2\n");
    };
    for segment in hatches {
        write_line(&mut dxf, "HATCHING", LineStyle::Default, segment);
    }
    for segment in drafting {
        write_line(&mut dxf, "DRAFTING", LineStyle::Default, segment);
    }
    for cut in cuts {
        for segment in cut.strokes {
            write_line(&mut dxf, "CUTTING_PLANES", LineStyle::Default, segment);
        }
        for label in cut.label_positions {
            write_label(&mut dxf, "CUTTING_PLANES", label, cut.label);
        }
    }
    for line in visible_lines {
        write_line(
            &mut dxf,
            layer(line.construction),
            line.style,
            [line.start, line.end].map(|index| geometry.points[index].position),
        );
    }
    for circle in geometry
        .circles
        .iter()
        .filter(|circle| geometry.render.construction || !circle.construction)
    {
        write_entity(
            &mut dxf,
            "CIRCLE",
            "AcDbCircle",
            layer(circle.construction),
            LineStyle::Default,
        );
        dxf_coordinates(&mut dxf, circle.center, 10);
        writeln!(dxf, "40\n{}", circle.radius).unwrap();
    }
    for arc in visible_arcs(geometry) {
        write_arc(
            &mut dxf,
            DimensionArc {
                center: geometry.points[arc.center].position,
                radius: arc.radius,
                start: arc.start_angle(geometry),
                sweep: arc.sweep,
            },
            layer(arc.construction),
            arc.style,
        );
    }
    let mut curve_diagnostics = Vec::new();
    for curve in visible_curves(geometry) {
        let layer = layer(curve.construction);
        match curve.shape {
            CurveShape::Ellipse {
                center,
                mut major,
                minor,
                mut start,
                sweep,
            } => {
                let mut ratio = minor.norm() / major.norm();
                // At the circular limit, solver tolerance can put the second
                // axis just above the first. Keep the same path in DXF's basis.
                if ratio > 1.0 {
                    major = minor;
                    start -= FRAC_PI_2;
                    ratio = ratio.recip();
                }
                if ratio < 1e-6 {
                    let tolerance = major.norm() * 1e-6;
                    write_dxf_polyline(&mut dxf, layer, &curve.polyline(tolerance));
                    curve_diagnostics.push(diagnostic(
                        "dxf_curve_approximation",
                        None,
                        format!(
                            "ellipse '{}' is below DXF's supported axis ratio and was approximated with a {} {} chord-error tolerance",
                            curve.name, tolerance, geometry.units
                        ),
                    ));
                    continue;
                }
                let (start, end, normal) = if curve.endpoints.is_none() {
                    (0.0, TAU, 1)
                } else {
                    // DXF follows increasing parameters around the extrusion
                    // vector. A negative normal preserves clockwise traversal.
                    let direction = sweep.signum();
                    let start = (direction * start).rem_euclid(TAU);
                    (
                        start,
                        (start + sweep.abs()).rem_euclid(TAU),
                        direction as i8,
                    )
                };
                write_entity(
                    &mut dxf,
                    "ELLIPSE",
                    "AcDbEllipse",
                    layer,
                    LineStyle::Default,
                );
                dxf_coordinates(&mut dxf, center, 10);
                dxf_coordinates(&mut dxf, major, 11);
                writeln!(
                    dxf,
                    "210\n0\n220\n0\n230\n{normal}\n40\n{ratio}\n41\n{start}\n42\n{end}",
                )
                .unwrap();
            }
            CurveShape::Parabola { .. } | CurveShape::Hyperbola { .. } => {
                if let Some(control) = curve.rational_quadratic() {
                    const KNOTS: [f64; 6] = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
                    write_dxf_spline(&mut dxf, layer, 2, &KNOTS, &control, false);
                } else {
                    write_dxf_polyline(
                        &mut dxf,
                        layer,
                        &curve.polyline(curve_export_tolerance(curve)),
                    );
                    curve_diagnostics.push(diagnostic(
                        "dxf_curve_approximation",
                        None,
                        format!(
                            "curve '{}' could not be encoded as a quadratic spline",
                            curve.name
                        ),
                    ));
                }
            }
            CurveShape::Spline {
                degree,
                ref controls,
                ref weights,
                ref knots,
                start,
                end,
            } => {
                if start == knots[degree] && end == knots[controls.len()] {
                    let weighted: Vec<_> = controls
                        .iter()
                        .copied()
                        .zip(weights.iter().copied())
                        .collect();
                    let closed = curve.endpoints.is_some_and(|[a, b]| {
                        geometry.profile_vertex(a) == geometry.profile_vertex(b)
                    });
                    write_dxf_spline(&mut dxf, layer, degree, knots, &weighted, closed);
                    continue;
                }
                let spans = curve.bezier_spans();
                if spans.is_empty() {
                    let (points, error) = curve.polyline_with_error(curve_export_tolerance(curve));
                    write_dxf_polyline(&mut dxf, layer, &points);
                    curve_diagnostics.push(diagnostic(
                        "dxf_curve_approximation",
                        None,
                        format!(
                            "spline '{}' could not be encoded exactly and was approximated with chord error at most {error} {}",
                            curve.name, geometry.units
                        ),
                    ));
                    continue;
                }
                let mut knots = vec![0.0; 2 * (degree + 1)];
                knots[degree + 1..].fill(1.0);
                for part in spans {
                    write_dxf_spline(&mut dxf, layer, degree, &knots, &part, false);
                }
            }
        }
    }
    for (point, _) in geometry
        .points
        .iter()
        .zip(isolated_point_mask(geometry))
        .filter(|(_, isolated)| *isolated)
    {
        write_entity(
            &mut dxf,
            "POINT",
            "AcDbPoint",
            layer(point.construction),
            LineStyle::Default,
        );
        dxf_coordinates(&mut dxf, point.position, 10);
    }
    let DimensionLayout {
        drawings,
        mut diagnostics,
        ..
    } = layout_dimensions(geometry, height, None, |label| {
        estimated_label(label, height)
    });
    diagnostics.extend(curve_diagnostics);
    for dimension in drawings {
        for segment in dimension.strokes {
            write_line(&mut dxf, "DIMENSIONS", LineStyle::Default, segment);
        }
        if let Some(arc) = dimension.arc {
            write_arc(&mut dxf, arc, "DIMENSIONS", LineStyle::Default);
        }
        write_label(&mut dxf, "DIMENSIONS", dimension.anchor, &dimension.label);
    }
    dxf.push_str("0\nENDSEC\n0\nEOF\n");
    DrawingExport {
        data: dxf,
        diagnostics,
    }
}

fn dxf_coordinates(dxf: &mut String, point: Position, code: u8) {
    writeln!(
        dxf,
        "{code}\n{}\n{}\n{}\n{}\n0",
        point.x,
        code + 10,
        point.y,
        code + 20
    )
    .unwrap();
}

fn write_entity(dxf: &mut String, kind: &str, class: &str, layer: &str, style: LineStyle) {
    let linetype = if style == LineStyle::Dashed {
        "6\nDASHED\n"
    } else {
        ""
    };
    writeln!(
        dxf,
        "0\n{kind}\n100\nAcDbEntity\n8\n{layer}\n{linetype}100\n{class}"
    )
    .unwrap();
}

fn write_line(dxf: &mut String, layer: &str, style: LineStyle, [a, b]: [Position; 2]) {
    write_entity(dxf, "LINE", "AcDbLine", layer, style);
    dxf_coordinates(dxf, a, 10);
    dxf_coordinates(dxf, b, 11);
}

fn write_dxf_polyline(dxf: &mut String, layer: &str, points: &[Position]) {
    for pair in points.windows(2) {
        write_line(dxf, layer, LineStyle::Default, [pair[0], pair[1]]);
    }
}

fn write_dxf_spline(
    dxf: &mut String,
    layer: &str,
    degree: usize,
    knots: &[f64],
    control: &[(Position, f64)],
    closed: bool,
) {
    let rational = control.iter().any(|&(_, weight)| weight != 1.0);
    let flags = 8 | (u8::from(rational) << 2) | u8::from(closed);
    write_entity(dxf, "SPLINE", "AcDbSpline", layer, LineStyle::Default);
    writeln!(
        dxf,
        "210\n0\n220\n0\n230\n1\n70\n{flags}\n71\n{degree}\n72\n{}\n73\n{}\n74\n0",
        knots.len(),
        control.len(),
    )
    .unwrap();
    for knot in knots {
        writeln!(dxf, "40\n{knot}").unwrap();
    }
    if rational {
        for (_, weight) in control {
            writeln!(dxf, "41\n{weight}").unwrap();
        }
    }
    for &(point, _) in control {
        dxf_coordinates(dxf, point, 10);
    }
}
