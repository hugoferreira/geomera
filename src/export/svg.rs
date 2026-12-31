//! SVG drawing export with y-up geometry mapped into SVG coordinates.
use super::{DrawingExport, curve_export_tolerance, drawing_size};
use crate::dimensions::{estimated_label, layout_dimensions};
use crate::presentation::{visible_arcs, visible_curves};
use crate::{
    CurveShape, DimensionArc, DimensionDrawing, DimensionLayout, Geometry, LineStyle, Position,
    SolvedCurve, cutting_plane_drawings, drafting_segments, hatch_strokes, isolated_point_mask,
    view_bounds,
};
use std::f64::consts::PI;
use std::fmt::Write as _;

pub fn render_svg(geometry: &Geometry) -> String {
    render_svg_with_diagnostics(geometry).data
}

pub fn render_svg_with_diagnostics(geometry: &Geometry) -> DrawingExport {
    let mut bounds = view_bounds(geometry);
    let isolated = isolated_point_mask(geometry);
    let size = drawing_size(bounds);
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
