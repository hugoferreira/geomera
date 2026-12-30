use super::*;
use crate::arc_geometry::{angle_travel, point_on_circle};
use crate::dimensions::estimated_label;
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
    let mut bounds = view_bounds(geometry);
    let span = bounds.max.minus(bounds.min);
    let size = span.x.max(span.y).max(1e-6);
    let margin = size * 0.08;
    let stroke = size * 0.003;
    let dash_pattern = format!(" stroke-dasharray=\"{} {}\"", stroke * 5.0, stroke * 4.0);
    let font = size * 0.035;
    let drawings = dimension_drawings(geometry, font, |label| estimated_label(label, font));
    for dimension in &drawings {
        let points = dimension.strokes.iter().flatten().copied();
        for point in points
            .chain(dimension.arc.into_iter().flat_map(DimensionArc::extrema))
            .chain([dimension.label_bounds.min, dimension.label_bounds.max])
        {
            bounds.min.x = bounds.min.x.min(point.x);
            bounds.min.y = bounds.min.y.min(point.y);
            bounds.max.x = bounds.max.x.max(point.x);
            bounds.max.y = bounds.max.y.max(point.y);
        }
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
    dimension_drawings(geometry, text_height, |label| {
        estimated_label(label, text_height)
    })
    .into_iter()
    .map(|dimension| (dimension.anchor, dimension.label))
    .collect()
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
    let hatches = hatch_strokes(geometry, 0.0);
    let layers = [
        ("SKETCH", 7),
        ("CONSTRUCTION", 8),
        ("DIMENSIONS", 3),
        ("HATCHING", 8),
    ];
    let layers = &layers[..3 + usize::from(!hatches.is_empty())];
    writeln!(dxf, "0\nTABLE\n2\nLAYER\n70\n{}", layers.len()).unwrap();
    for (layer, color) in layers {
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
    let write_arc = |dxf: &mut String, arc: DimensionArc, layer, style| {
        dxf.push_str(&entity("ARC", "AcDbCircle", layer, style));
        coordinates(dxf, arc.center, 10);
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
    for [a, b] in hatches {
        dxf.push_str(&entity("LINE", "AcDbLine", "HATCHING", LineStyle::Default));
        coordinates(&mut dxf, a, 10);
        coordinates(&mut dxf, b, 11);
    }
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
    for dimension in dimension_drawings(geometry, height, |label| estimated_label(label, height)) {
        for [a, b] in dimension.strokes {
            dxf.push_str(&entity(
                "LINE",
                "AcDbLine",
                "DIMENSIONS",
                LineStyle::Default,
            ));
            coordinates(&mut dxf, a, 10);
            coordinates(&mut dxf, b, 11);
        }
        if let Some(arc) = dimension.arc {
            write_arc(&mut dxf, arc, "DIMENSIONS", LineStyle::Default);
        }
        dxf.push_str(&entity(
            "TEXT",
            "AcDbText",
            "DIMENSIONS",
            LineStyle::Default,
        ));
        coordinates(&mut dxf, dimension.anchor, 10);
        writeln!(
            dxf,
            "40\n{height}\n1\n{}\n72\n1",
            dimension.label.replace('Ø', "%%c").replace('°', "%%d")
        )
        .unwrap();
        coordinates(&mut dxf, dimension.anchor, 11);
        dxf.push_str("100\nAcDbText\n73\n2\n");
    }
    dxf.push_str("0\nENDSEC\n0\nEOF\n");
    dxf
}
