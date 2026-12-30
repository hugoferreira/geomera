use super::*;
use crate::arc_geometry::{angle_travel, point_on_circle};
use std::f64::consts::FRAC_PI_2;
use std::fmt::Write as _;

pub fn view_bounds(geometry: &Geometry) -> Bounds {
    let mut bounds = Bounds {
        min: Position::new(f64::INFINITY, f64::INFINITY),
        max: Position::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
    };
    let mut include = |point: Position| {
        bounds.min.x = bounds.min.x.min(point.x);
        bounds.min.y = bounds.min.y.min(point.y);
        bounds.max.x = bounds.max.x.max(point.x);
        bounds.max.y = bounds.max.y.max(point.y);
    };
    for (index, point) in geometry.points.iter().enumerate() {
        if visible_isolated_point(geometry, index) {
            include(point.position);
        }
    }
    for line in geometry
        .lines
        .iter()
        .filter(|line| geometry.render.construction || !line.construction)
    {
        include(geometry.points[line.start].position);
        include(geometry.points[line.end].position);
    }
    for circle in geometry
        .circles
        .iter()
        .filter(|circle| geometry.render.construction || !circle.construction)
    {
        include(Position::new(
            circle.center.x - circle.radius,
            circle.center.y - circle.radius,
        ));
        include(Position::new(
            circle.center.x + circle.radius,
            circle.center.y + circle.radius,
        ));
    }
    for arc in visible_arcs(geometry) {
        let start_angle = arc.start_angle(geometry);
        include(geometry.points[arc.start].position);
        include(geometry.points[arc.end].position);
        let center = geometry.points[arc.center].position;
        for quadrant in 0..4 {
            let angle = f64::from(quadrant) * FRAC_PI_2;
            if angle_travel(start_angle, arc.sweep, angle) <= arc.sweep.abs() {
                include(point_on_circle(center, arc.radius, angle));
            }
        }
    }
    if !bounds.min.x.is_finite() {
        return Bounds {
            min: Position::new(-1.0, -1.0),
            max: Position::new(1.0, 1.0),
        };
    }
    bounds
}

pub fn visible_isolated_point(geometry: &Geometry, index: usize) -> bool {
    let point = &geometry.points[index];
    (geometry.render.construction || !point.construction)
        && !geometry.lines.iter().any(|line| {
            (geometry.render.construction || !line.construction)
                && (line.start == index || line.end == index)
        })
        && !visible_arcs(geometry).any(|arc| arc.start == index || arc.end == index)
}

fn visible_arcs(geometry: &Geometry) -> impl Iterator<Item = &SolvedArc> {
    geometry
        .arcs
        .iter()
        .filter(|arc| geometry.render.construction || !arc.construction)
}

pub fn render_svg(geometry: &Geometry) -> String {
    let bounds = view_bounds(geometry);
    let span = bounds.max.minus(bounds.min);
    let size = span.x.max(span.y).max(1e-6);
    let margin = size
        * if geometry.render.dimensions {
            0.22
        } else {
            0.08
        };
    let stroke = size * 0.003;
    let dash_pattern = format!(" stroke-dasharray=\"{} {}\"", stroke * 5.0, stroke * 4.0);
    let font = size * 0.035;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" role=\"img\">\n<title>{}</title>\n",
        bounds.min.x - margin,
        -bounds.max.y - margin,
        span.x + 2.0 * margin,
        span.y + 2.0 * margin,
        xml(&geometry.name),
    );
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
        for (index, point) in geometry.points.iter().enumerate().filter(|(index, point)| {
            point.construction == construction && visible_isolated_point(geometry, *index)
        }) {
            let p = geometry.points[index].position;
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
    if geometry.render.dimensions {
        writeln!(svg, "<g fill=\"#355d70\" font-family=\"sans-serif\" font-size=\"{font}\" text-anchor=\"middle\" dominant-baseline=\"central\">").unwrap();
        for (position, label) in dimensions(geometry, font) {
            writeln!(
                svg,
                "<text x=\"{}\" y=\"{}\">{}</text>",
                position.x,
                -position.y,
                xml(&label)
            )
            .unwrap();
        }
        svg.push_str("</g>\n");
    }
    svg.push_str("</svg>\n");
    svg
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Place dimension labels using the requested text height in sketch units.
pub fn dimensions(geometry: &Geometry, text_height: f64) -> Vec<(Position, String)> {
    if !geometry.render.dimensions {
        return Vec::new();
    }
    let mut labels = Vec::new();
    for line in geometry
        .lines
        .iter()
        .filter(|line| geometry.render.construction || !line.construction)
    {
        let a = geometry.points[line.start].position;
        let b = geometry.points[line.end].position;
        let edge = b.minus(a);
        let length = edge.norm();
        let mid = a.midpoint(b);
        let text = format!("{} {}", dimension_number(length), geometry.units);
        let normal = Position::new(edge.y / length, -edge.x / length);
        labels.push((offset_label(mid, normal, &text, text_height), text));
    }
    for circle in geometry
        .circles
        .iter()
        .filter(|circle| geometry.render.construction || !circle.construction)
    {
        labels.push((
            Position::new(
                circle.center.x,
                circle.center.y + circle.radius + text_height,
            ),
            format!(
                "Ø{} {}",
                dimension_number(2.0 * circle.radius),
                geometry.units
            ),
        ));
    }
    for arc in visible_arcs(geometry) {
        let mid = arc.point_at(geometry, 0.5);
        let (y, x) = (arc.start_angle(geometry) + arc.sweep * 0.5).sin_cos();
        let text = format!("R{} {}", dimension_number(arc.radius), geometry.units);
        let label = offset_label(mid, Position::new(x, y), &text, text_height);
        labels.push((label, text));
    }
    labels
}

fn offset_label(mid: Position, normal: Position, text: &str, text_height: f64) -> Position {
    let width = text.chars().count() as f64 * 0.65 * text_height;
    let offset = 0.5 * (normal.x.abs() * width + normal.y.abs() * text_height) + 0.55 * text_height;
    Position::new(mid.x + offset * normal.x, mid.y + offset * normal.y)
}

fn dimension_number(value: f64) -> String {
    if value < 0.001 {
        return format!("{value:.3e}");
    }
    format!("{value:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}

pub fn render_dxf(geometry: &Geometry) -> String {
    fn coordinates(dxf: &mut String, p: Position, x: u8) {
        writeln!(dxf, "{x}\n{}\n{}\n{}\n{}\n0", p.x, x + 10, p.y, x + 20).unwrap();
    }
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
    dxf.push_str("0\nTABLE\n2\nLAYER\n70\n3\n");
    for (layer, color) in [("SKETCH", 7), ("CONSTRUCTION", 8), ("DIMENSIONS", 3)] {
        writeln!(dxf, "0\nLAYER\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n2\n{layer}\n70\n0\n62\n{color}\n6\nCONTINUOUS").unwrap();
    }
    dxf.push_str("0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    let entity = |kind: &str, class: &str, layer: &str, style: LineStyle| {
        let linetype = if style == LineStyle::Dashed {
            "6\nDASHED\n"
        } else {
            ""
        };
        format!("0\n{kind}\n100\nAcDbEntity\n8\n{layer}\n{linetype}100\n{class}\n")
    };
    let layer = |construction| {
        if construction {
            "CONSTRUCTION"
        } else {
            "SKETCH"
        }
    };
    for line in visible_lines {
        dxf.push_str(&entity(
            "LINE",
            "AcDbLine",
            layer(line.construction),
            line.style,
        ));
        coordinates(&mut dxf, geometry.points[line.start].position, 10);
        coordinates(&mut dxf, geometry.points[line.end].position, 11);
    }
    for circle in geometry
        .circles
        .iter()
        .filter(|circle| geometry.render.construction || !circle.construction)
    {
        dxf.push_str(&entity(
            "CIRCLE",
            "AcDbCircle",
            layer(circle.construction),
            LineStyle::Default,
        ));
        coordinates(&mut dxf, circle.center, 10);
        writeln!(dxf, "40\n{}", circle.radius).unwrap();
    }
    for arc in visible_arcs(geometry) {
        dxf.push_str(&entity(
            "ARC",
            "AcDbCircle",
            layer(arc.construction),
            arc.style,
        ));
        coordinates(&mut dxf, geometry.points[arc.center].position, 10);
        let start = arc.start_angle(geometry);
        let end = start + arc.sweep;
        // DXF traverses counterclockwise around +Z. Exchange the endpoints for clockwise arcs.
        let (start, end) = if arc.sweep < 0.0 {
            (end, start)
        } else {
            (start, end)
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
    }
    for (index, point) in geometry
        .points
        .iter()
        .enumerate()
        .filter(|(index, _)| visible_isolated_point(geometry, *index))
    {
        dxf.push_str(&entity(
            "POINT",
            "AcDbPoint",
            layer(point.construction),
            LineStyle::Default,
        ));
        coordinates(&mut dxf, geometry.points[index].position, 10);
    }
    let height = span.x.max(span.y).max(1e-6) * 0.028;
    for (position, label) in dimensions(geometry, height) {
        dxf.push_str(&entity(
            "TEXT",
            "AcDbText",
            "DIMENSIONS",
            LineStyle::Default,
        ));
        coordinates(&mut dxf, position, 10);
        writeln!(dxf, "40\n{height}\n1\n{}\n72\n1", label.replace('Ø', "%%c")).unwrap();
        coordinates(&mut dxf, position, 11);
        dxf.push_str("100\nAcDbText\n73\n2\n");
    }
    dxf.push_str("0\nENDSEC\n0\nEOF\n");
    dxf
}
