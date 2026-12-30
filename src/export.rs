use super::*;
use crate::dimensions::{estimated_label, layout_dimensions};
use crate::presentation::{visible_arcs, visible_curves};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::fmt::Write as _;

/// A drawing export with diagnostics from placing its annotations.
pub struct DrawingExport {
    pub data: String,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn render_svg(geometry: &Geometry) -> String {
    render_svg_with_diagnostics(geometry).data
}

pub fn render_svg_with_diagnostics(geometry: &Geometry) -> DrawingExport {
    let mut bounds = view_bounds(geometry);
    let isolated = isolated_point_mask(geometry);
    let span = bounds.max.minus(bounds.min);
    let size = span.x.max(span.y).max(1e-6);
    let margin = size * 0.08;
    let stroke = size * 0.003;
    let dash_pattern = format!(" stroke-dasharray=\"{} {}\"", stroke * 5.0, stroke * 4.0);
    let font = size * 0.035;
    let cuts: Vec<_> =
        cutting_plane_drawings(geometry, font, |label| estimated_label(label, font)).collect();
    let DimensionLayout {
        drawings,
        diagnostics,
        ..
    } = layout_dimensions(geometry, font, None, |label| estimated_label(label, font));
    let dimension_points = drawings.iter().flat_map(|dimension| {
        dimension
            .strokes
            .iter()
            .flatten()
            .copied()
            .chain(dimension.arc.into_iter().flat_map(DimensionArc::extrema))
            .chain([dimension.label_bounds.min, dimension.label_bounds.max])
    });
    let cut_points = cuts.iter().flat_map(|cut| {
        cut.strokes.iter().flatten().copied().chain(
            cut.label_bounds
                .into_iter()
                .flat_map(|bounds| [bounds.min, bounds.max]),
        )
    });
    for point in dimension_points.chain(cut_points) {
        bounds.min.x = bounds.min.x.min(point.x);
        bounds.min.y = bounds.min.y.min(point.y);
        bounds.max.x = bounds.max.x.max(point.x);
        bounds.max.y = bounds.max.y.max(point.y);
    }
    let span = bounds.max.minus(bounds.min);
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" role=\"img\">\n<title>{}</title>\n",
        bounds.min.x - margin,
        -bounds.max.y - margin,
        span.x + 2.0 * margin,
        span.y + 2.0 * margin,
        xml(&geometry.name),
    );
    let descriptions: Vec<_> = drawings
        .iter()
        .filter_map(DimensionDrawing::label_description)
        .chain(
            cuts.iter()
                .map(|cut| format!("Cutting plane {}", cut.label)),
        )
        .collect();
    if !descriptions.is_empty() {
        writeln!(svg, "<desc>{}</desc>", xml(&descriptions.join(". "))).unwrap();
    }
    let hatches = hatch_strokes(geometry, 0.0);
    if !hatches.is_empty() {
        writeln!(
            svg,
            "<g class=\"hatching\" stroke=\"#708597\" stroke-width=\"{}\">",
            stroke * 0.5
        )
        .unwrap();
        for [a, b] in hatches {
            writeln!(
                svg,
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>",
                a.x, -a.y, b.x, -b.y
            )
            .unwrap();
        }
        svg.push_str("</g>\n");
    }
    let drafting = drafting_segments(geometry, size / 10.0);
    if !drafting.is_empty() {
        writeln!(
            svg,
            "<g class=\"drafting\" stroke=\"#526e7a\" stroke-width=\"{}\">",
            stroke * 0.65
        )
        .unwrap();
        for [a, b] in drafting {
            writeln!(
                svg,
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>",
                a.x, -a.y, b.x, -b.y
            )
            .unwrap();
        }
        svg.push_str("</g>\n");
    }
    for (construction, color) in [(false, "#164454"), (true, "#708597")] {
        if construction && !geometry.render.construction {
            continue;
        }
        let dash = if construction { &dash_pattern } else { "" };
        writeln!(
            svg,
            "<g fill=\"none\" stroke=\"{color}\" stroke-width=\"{stroke}\"{dash}>"
        )
        .unwrap();
        for line in geometry
            .lines
            .iter()
            .filter(|line| line.construction == construction)
        {
            let a = geometry.points[line.start].position;
            let b = geometry.points[line.end].position;
            let dash = if !construction && line.style == LineStyle::Dashed {
                &dash_pattern
            } else {
                ""
            };
            writeln!(
                svg,
                "<line id=\"{}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"{dash}/>",
                xml(&line.name),
                a.x,
                -a.y,
                b.x,
                -b.y
            )
            .unwrap();
        }
        for circle in geometry
            .circles
            .iter()
            .filter(|circle| circle.construction == construction)
        {
            writeln!(
                svg,
                "<circle id=\"{}\" cx=\"{}\" cy=\"{}\" r=\"{}\"/>",
                xml(&circle.name),
                circle.center.x,
                -circle.center.y,
                circle.radius
            )
            .unwrap();
        }
        for arc in visible_arcs(geometry).filter(|arc| arc.construction == construction) {
            let a = geometry.points[arc.start].position;
            let b = geometry.points[arc.end].position;
            let large = u8::from(arc.sweep.abs() > std::f64::consts::PI);
            let clockwise = u8::from(arc.sweep < 0.0);
            let dash = if !construction && arc.style == LineStyle::Dashed {
                &dash_pattern
            } else {
                ""
            };
            writeln!(
                svg,
                "<path id=\"{}\" d=\"M {} {} A {} {} 0 {large} {clockwise} {} {}\"{dash}/>",
                xml(&arc.name),
                a.x,
                -a.y,
                arc.radius,
                arc.radius,
                b.x,
                -b.y,
            )
            .unwrap();
        }
        for curve in visible_curves(geometry).filter(|curve| curve.construction == construction) {
            write_svg_curve(&mut svg, curve);
        }
        for (point, _) in geometry
            .points
            .iter()
            .zip(&isolated)
            .filter(|(point, isolated)| point.construction == construction && **isolated)
        {
            let p = point.position;
            writeln!(
                svg,
                "<circle id=\"{}\" cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{color}\"/>",
                xml(&point.name),
                p.x,
                -p.y,
                stroke * 1.3
            )
            .unwrap();
        }
        svg.push_str("</g>\n");
    }
    if !cuts.is_empty() {
        writeln!(svg, "<g class=\"cutting-planes\" stroke=\"#526e7a\" stroke-width=\"{}\" fill=\"#355d70\" font-family=\"sans-serif\" font-size=\"{font}\" text-anchor=\"middle\" dominant-baseline=\"central\">", stroke * 1.25).unwrap();
        for cut in cuts {
            for [a, b] in cut.strokes {
                writeln!(
                    svg,
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>",
                    a.x, -a.y, b.x, -b.y
                )
                .unwrap();
            }
            for label in cut.label_positions {
                writeln!(
                    svg,
                    "<text x=\"{}\" y=\"{}\" stroke=\"none\">{}</text>",
                    label.x,
                    -label.y,
                    xml(cut.label)
                )
                .unwrap();
            }
        }
        svg.push_str("</g>\n");
    }
    if !drawings.is_empty() {
        writeln!(svg, "<g fill=\"#355d70\" font-family=\"sans-serif\" font-size=\"{font}\" text-anchor=\"middle\" dominant-baseline=\"central\">").unwrap();
        for dimension in drawings {
            if let Some(arc) = dimension.arc {
                let a = arc.point_at(0.0);
                let b = arc.point_at(1.0);
                let large = u8::from(arc.sweep.abs() > std::f64::consts::PI);
                let clockwise = u8::from(arc.sweep < 0.0);
                writeln!(
                    svg,
                    "<path d=\"M {} {} A {} {} 0 {large} {clockwise} {} {}\" fill=\"none\" stroke=\"#355d70\" stroke-width=\"{}\"/>",
                    a.x, -a.y, arc.radius, arc.radius, b.x, -b.y, stroke * 0.65
                )
                .unwrap();
            }
            for [a, b] in dimension.strokes {
                writeln!(
                    svg,
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#355d70\" stroke-width=\"{}\"/>",
                    a.x, -a.y, b.x, -b.y, stroke * 0.65
                )
                .unwrap();
            }
            writeln!(
                svg,
                "<text x=\"{}\" y=\"{}\">{}</text>",
                dimension.anchor.x,
                -dimension.anchor.y,
                xml(&dimension.label)
            )
            .unwrap();
        }
        svg.push_str("</g>\n");
    }
    svg.push_str("</svg>\n");
    DrawingExport {
        data: svg,
        diagnostics,
    }
}

fn write_svg_curve(svg: &mut String, curve: &SolvedCurve) {
    match curve.shape {
        CurveShape::Ellipse {
            center,
            major,
            minor,
            sweep,
            ..
        } => {
            let id = xml(&curve.name);
            let rx = major.norm();
            let ry = minor.norm();
            let tilt = -major.y.atan2(major.x).to_degrees();
            if curve.endpoints.is_none() {
                let Position { x, y } = center;
                let y = -y;
                writeln!(
                    svg,
                    "<ellipse id=\"{id}\" cx=\"{x}\" cy=\"{y}\" rx=\"{rx}\" ry=\"{ry}\" transform=\"rotate({tilt} {x} {y})\"/>",
                )
                .unwrap();
            } else {
                let start = curve.point_at(0.0);
                let end = curve.point_at(1.0);
                let large = u8::from(sweep.abs() > PI);
                let clockwise = u8::from(sweep < 0.0);
                writeln!(
                    svg,
                    "<path id=\"{id}\" d=\"M {} {} A {rx} {ry} {tilt} {large} {clockwise} {} {}\"/>",
                    start.x, -start.y, end.x, -end.y,
                )
                .unwrap();
            }
        }
        CurveShape::Parabola { .. } => {
            if let Some([(start, _), (control, _), (end, _)]) = curve.rational_quadratic() {
                writeln!(
                    svg,
                    "<path id=\"{}\" d=\"M {} {} Q {} {} {} {}\"/>",
                    xml(&curve.name),
                    start.x,
                    -start.y,
                    control.x,
                    -control.y,
                    end.x,
                    -end.y,
                )
                .unwrap();
            } else {
                write_svg_approximation(svg, curve);
            }
        }
        CurveShape::Hyperbola { .. } => write_svg_approximation(svg, curve),
        CurveShape::Spline { degree, .. } => {
            if !write_svg_polynomial_spline(svg, curve, degree) {
                write_svg_approximation(svg, curve);
            }
        }
    }
}

fn write_svg_polynomial_spline(svg: &mut String, curve: &SolvedCurve, degree: usize) -> bool {
    let command = match degree {
        1 => 'L',
        2 => 'Q',
        3 => 'C',
        _ => return false,
    };
    let spans = curve.bezier_spans();
    if spans.is_empty()
        || spans.iter().any(|control| {
            control.len() != degree + 1 || control.iter().any(|&(_, weight)| weight != control[0].1)
        })
    {
        return false;
    }
    write!(svg, "<path id=\"{}\" d=\"", xml(&curve.name)).unwrap();
    let mut end: Option<Position> = None;
    for span in &spans {
        let start = span[0].0;
        if end.is_none_or(|end| {
            let scale = start.norm().max(end.norm()).max(1.0);
            start.minus(end).norm() > 32.0 * f64::EPSILON * scale
        }) {
            if end.is_some() {
                svg.push(' ');
            }
            write!(svg, "M {} {}", start.x, -start.y).unwrap();
        }
        write!(svg, " {command}").unwrap();
        for &(point, _) in &span[1..] {
            write!(svg, " {} {}", point.x, -point.y).unwrap();
        }
        end = Some(span[degree].0);
    }
    svg.push_str("\"/>\n");
    true
}

fn curve_export_tolerance(curve: &SolvedCurve) -> f64 {
    let bounds = curve.bounds();
    bounds.max.minus(bounds.min).norm() * 1e-6
}

fn write_svg_approximation(svg: &mut String, curve: &SolvedCurve) {
    let (points, error) = curve.polyline_with_error(curve_export_tolerance(curve));
    let [start, tail @ ..] = points.as_slice() else {
        return;
    };
    write!(svg, "<path id=\"{}\"", xml(&curve.name)).unwrap();
    if error.is_finite() {
        write!(svg, " data-maximum-chord-error=\"{error}\"").unwrap();
    }
    write!(svg, " d=\"M {} {}", start.x, -start.y).unwrap();
    for point in tail {
        write!(svg, " L {} {}", point.x, -point.y).unwrap();
    }
    svg.push_str("\"/>\n");
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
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
    let bounds = view_bounds(geometry);
    let span = bounds.max.minus(bounds.min);
    let visible_lines = geometry
        .lines
        .iter()
        .filter(|line| geometry.render.construction || !line.construction);
    if visible_lines
        .clone()
        .any(|line| line.style == LineStyle::Dashed)
        || visible_arcs(geometry).any(|arc| arc.style == LineStyle::Dashed)
    {
        let stroke = span.x.max(span.y).max(1e-6) * 0.003;
        let (dash, gap) = (5.0 * stroke, 4.0 * stroke);
        dxf.push_str("0\nTABLE\n2\nLTYPE\n100\nAcDbSymbolTable\n70\n2\n");
        dxf.push_str("0\nLTYPE\n100\nAcDbSymbolTableRecord\n100\nAcDbLinetypeTableRecord\n2\nCONTINUOUS\n70\n0\n3\nSolid line\n72\n65\n73\n0\n40\n0\n");
        writeln!(dxf, "0\nLTYPE\n100\nAcDbSymbolTableRecord\n100\nAcDbLinetypeTableRecord\n2\nDASHED\n70\n0\n3\nDashed line\n72\n65\n73\n2\n40\n{}\n49\n{dash}\n74\n0\n49\n{}\n74\n0\n0\nENDTAB", dash + gap, -gap).unwrap();
    }
    let hatches = hatch_strokes(geometry, 0.0);
    let drafting = drafting_segments(geometry, span.x.max(span.y).max(1e-6) / 10.0);
    let height = span.x.max(span.y).max(1e-6) * 0.028;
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
        dxf.push_str(&dxf_entity("ARC", "AcDbCircle", layer, style));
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
        dxf.push_str(&dxf_entity("TEXT", "AcDbText", layer, LineStyle::Default));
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
    for [a, b] in hatches {
        dxf.push_str(&dxf_entity(
            "LINE",
            "AcDbLine",
            "HATCHING",
            LineStyle::Default,
        ));
        dxf_coordinates(&mut dxf, a, 10);
        dxf_coordinates(&mut dxf, b, 11);
    }
    for [a, b] in drafting {
        dxf.push_str(&dxf_entity(
            "LINE",
            "AcDbLine",
            "DRAFTING",
            LineStyle::Default,
        ));
        dxf_coordinates(&mut dxf, a, 10);
        dxf_coordinates(&mut dxf, b, 11);
    }
    for cut in cuts {
        for [a, b] in cut.strokes {
            dxf.push_str(&dxf_entity(
                "LINE",
                "AcDbLine",
                "CUTTING_PLANES",
                LineStyle::Default,
            ));
            dxf_coordinates(&mut dxf, a, 10);
            dxf_coordinates(&mut dxf, b, 11);
        }
        for label in cut.label_positions {
            write_label(&mut dxf, "CUTTING_PLANES", label, cut.label);
        }
    }
    for line in visible_lines {
        dxf.push_str(&dxf_entity(
            "LINE",
            "AcDbLine",
            layer(line.construction),
            line.style,
        ));
        dxf_coordinates(&mut dxf, geometry.points[line.start].position, 10);
        dxf_coordinates(&mut dxf, geometry.points[line.end].position, 11);
    }
    for circle in geometry
        .circles
        .iter()
        .filter(|circle| geometry.render.construction || !circle.construction)
    {
        dxf.push_str(&dxf_entity(
            "CIRCLE",
            "AcDbCircle",
            layer(circle.construction),
            LineStyle::Default,
        ));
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
                dxf.push_str(&dxf_entity(
                    "ELLIPSE",
                    "AcDbEllipse",
                    layer,
                    LineStyle::Default,
                ));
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
        dxf.push_str(&dxf_entity(
            "POINT",
            "AcDbPoint",
            layer(point.construction),
            LineStyle::Default,
        ));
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
        for [a, b] in dimension.strokes {
            dxf.push_str(&dxf_entity(
                "LINE",
                "AcDbLine",
                "DIMENSIONS",
                LineStyle::Default,
            ));
            dxf_coordinates(&mut dxf, a, 10);
            dxf_coordinates(&mut dxf, b, 11);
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

fn dxf_entity(kind: &str, class: &str, layer: &str, style: LineStyle) -> String {
    let linetype = if style == LineStyle::Dashed {
        "6\nDASHED\n"
    } else {
        ""
    };
    format!("0\n{kind}\n100\nAcDbEntity\n8\n{layer}\n{linetype}100\n{class}\n")
}

fn write_dxf_polyline(dxf: &mut String, layer: &str, points: &[Position]) {
    for pair in points.windows(2) {
        dxf.push_str(&dxf_entity("LINE", "AcDbLine", layer, LineStyle::Default));
        dxf_coordinates(dxf, pair[0], 10);
        dxf_coordinates(dxf, pair[1], 11);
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
    dxf.push_str(&dxf_entity(
        "SPLINE",
        "AcDbSpline",
        layer,
        LineStyle::Default,
    ));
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

#[cfg(test)]
mod tests {
    use super::*;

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
