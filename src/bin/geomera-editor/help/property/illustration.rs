use crate::{
    help::{
        Declaration,
        drawing::{LabelPosition::Below, Point, Sketch, gridded_sketch},
    },
    icons::Icon,
};
use eframe::egui::{Align2, Painter, Rect};
use egui_pop_core::theme::Tokens;
use geomera::ConstraintKind;
use std::f32::consts::FRAC_PI_2;

#[derive(Clone, Copy)]
pub(super) enum Endpoint {
    Start,
    End,
}

#[derive(Clone, Copy)]
pub(super) enum Axis {
    X,
    Y,
}

#[derive(Clone, Copy)]
pub(in crate::help) enum Illustration {
    PathStart,
    PathEnd,
    Center,
    Length,
    Radius,
    Diameter,
    Sweep,
    Major,
    Minor,
    Focus1,
    Focus2,
    Focus,
    Vertex,
    Focal,
    Transverse,
    Conjugate,
    Support,
    X,
    Y,
}

impl Illustration {
    pub(super) fn role(self) -> &'static str {
        match self {
            Self::PathStart
            | Self::PathEnd
            | Self::Center
            | Self::Focus1
            | Self::Focus2
            | Self::Focus
            | Self::Vertex => "Point reference",
            Self::Length
            | Self::Radius
            | Self::Diameter
            | Self::Major
            | Self::Minor
            | Self::Focal
            | Self::Transverse
            | Self::Conjugate => "Length measurement",
            Self::Sweep => "Angular measurement",
            Self::Support => "Supporting path",
            Self::X | Self::Y => "Coordinate",
        }
    }

    pub(in crate::help) fn icon(self) -> Icon {
        match self {
            Self::PathStart
            | Self::PathEnd
            | Self::Center
            | Self::Focus1
            | Self::Focus2
            | Self::Focus
            | Self::Vertex => Icon::PointProperty,
            Self::Length => Icon::Constraint(ConstraintKind::Length),
            Self::Radius => Icon::Constraint(ConstraintKind::Radius),
            Self::Diameter => Icon::Constraint(ConstraintKind::Diameter),
            Self::Sweep => Icon::Constraint(ConstraintKind::Sweep),
            Self::X | Self::Y => Icon::Constraint(ConstraintKind::Coordinate),
            Self::Major | Self::Minor => Icon::Declaration(Declaration::Ellipse),
            Self::Focal => Icon::Declaration(Declaration::Parabola),
            Self::Transverse | Self::Conjugate => Icon::Declaration(Declaration::Hyperbola),
            Self::Support => Icon::Declaration(Declaration::Line),
        }
    }

    pub(in crate::help) fn preview(
        self,
        suffix: &str,
        painter: &Painter,
        rect: Rect,
        tokens: &Tokens,
    ) {
        let sketch = gridded_sketch(painter, rect, tokens);
        match self {
            Self::PathStart => endpoint(&sketch, suffix, Endpoint::Start),
            Self::PathEnd => endpoint(&sketch, suffix, Endpoint::End),
            Self::Length => {
                let (start, end) = ((29.0, 22.0), (91.0, 22.0));
                sketch.line(start, end);
                measurement(&sketch, start, end, &format!("Edge{suffix}"), (60.0, 42.0));
            }
            Self::Center | Self::Radius | Self::Diameter => round(&sketch, suffix, self),
            Self::Sweep => sweep(&sketch, suffix),
            Self::Major | Self::Minor | Self::Focus1 | Self::Focus2 => {
                ellipse(&sketch, suffix, self)
            }
            Self::Focus | Self::Vertex | Self::Focal => parabola(&sketch, suffix, self),
            Self::Transverse => hyperbola(&sketch, suffix, Axis::X),
            Self::Conjugate => hyperbola(&sketch, suffix, Axis::Y),
            Self::Support => support(&sketch, suffix),
            Self::X => coordinate(&sketch, suffix, Axis::X),
            Self::Y => coordinate(&sketch, suffix, Axis::Y),
        }
    }
}

fn endpoint(sketch: &Sketch, suffix: &str, endpoint: Endpoint) {
    let (start, end) = ((29.0, 22.0), (91.0, 22.0));
    sketch.line(start, end);
    let (selected, other, name) = match endpoint {
        Endpoint::Start => (start, end, "B"),
        Endpoint::End => (end, start, "A"),
    };
    sketch.point(selected, &format!("Edge{suffix}"), Below);
    sketch.point(other, name, Below);
}

fn round(sketch: &Sketch, suffix: &str, feature: Illustration) {
    let center = (60.0, 24.0);
    let radius = 19.0;
    sketch.circle(center, radius);
    let label = format!("H{suffix}");
    let (x, y) = center;
    let right = (x + radius, y);
    match feature {
        Illustration::Radius => measurement(sketch, center, right, &label, (102.0, 30.0)),
        Illustration::Diameter => measurement(sketch, (x - radius, y), right, &label, (60.0, 50.0)),
        _ => sketch.point(center, &label, Below),
    }
}

fn sweep(sketch: &Sketch, suffix: &str) {
    let center = (50.0, 15.0);
    let radius = 25.0;
    let start = (75.0, 15.0);
    let end = (50.0, 40.0);
    sketch.guide(center, start);
    sketch.guide(center, end);
    sketch.arc(center, radius, 0.0, -FRAC_PI_2);
    sketch.point(start, "A", crate::help::drawing::LabelPosition::Above);
    sketch.point(end, "B", Below);
    sketch.label((95.0, 24.0), &format!("Cap{suffix}"), Align2::CENTER_BOTTOM);
    sketch.label((95.0, 27.0), "90° clockwise", Align2::CENTER_TOP);
}

fn ellipse(sketch: &Sketch, suffix: &str, feature: Illustration) {
    let center = (57.0, 22.0);
    let (x, y) = center;
    let (major, minor) = (35.0_f32, 16.0_f32);
    sketch.outline((0..=48).map(|step| {
        let (sin, cos) = (std::f32::consts::TAU * step as f32 / 48.0).sin_cos();
        (x + major * cos, y - minor * sin)
    }));
    let major_tip = (x + major, y);
    let minor_tip = (x, y - minor);
    sketch.guide((x - major, y), major_tip);
    let label = format!("Bore{suffix}");
    match feature {
        Illustration::Major => measurement(sketch, center, major_tip, &label, (75.0, 42.0)),
        Illustration::Minor => measurement(sketch, center, minor_tip, &label, (55.0, 42.0)),
        _ => {
            let focal = (major * major - minor * minor).sqrt();
            let direction = if matches!(feature, Illustration::Focus1) {
                1.0
            } else {
                -1.0
            };
            sketch.dot(center);
            sketch.point((x + direction * focal, y), &label, Below);
        }
    }
}

fn parabola(sketch: &Sketch, suffix: &str, feature: Illustration) {
    let vertex = (44.0, 23.0);
    let focal = 12.0;
    let focus = (vertex.0 + focal, vertex.1);
    sketch.outline((0..=40).map(|step| {
        let dy = step as f32 - 20.0;
        (vertex.0 + dy * dy / (4.0 * focal), vertex.1 + dy)
    }));
    sketch.guide((30.0, vertex.1), (86.0, vertex.1));
    let label = format!("Reflector{suffix}");
    match feature {
        Illustration::Focus => sketch.point(focus, &label, Below),
        Illustration::Vertex => sketch.point(vertex, &label, Below),
        _ => measurement(sketch, vertex, focus, &label, (80.0, 32.0)),
    }
}

fn hyperbola(sketch: &Sketch, suffix: &str, axis: Axis) {
    let center = (45.0, 29.0);
    let (a, b) = (20.0_f32, 13.0_f32);
    let (x, y) = center;
    let vertex = (x + a, y);
    let conjugate_tip = (x, y - b);
    sketch.outline((-23..=14).map(|step| {
        let dy = step as f32;
        (x + a * (1.0 + (dy / b).powi(2)).sqrt(), y + dy)
    }));
    sketch.guide(center, vertex);
    sketch.guide(center, conjugate_tip);
    let (tip, label_at) = match axis {
        Axis::X => (vertex, (61.0, 41.0)),
        Axis::Y => (conjugate_tip, (42.0, 8.0)),
    };
    measurement(sketch, center, tip, &format!("Rim{suffix}"), label_at);
}

fn support(sketch: &Sketch, suffix: &str) {
    let (start, end) = ((26.0, 21.0), (61.0, 21.0));
    sketch.guide((12.0, 21.0), (113.0, 21.0));
    sketch.line(start, end);
    sketch.point(start, "A", Below);
    sketch.point(end, "B", Below);
    sketch.point((92.0, 21.0), "P", Below);
    sketch.label(
        (60.0, 13.0),
        &format!("Edge{suffix}"),
        Align2::CENTER_BOTTOM,
    );
}

fn coordinate(sketch: &Sketch, suffix: &str, axis: Axis) {
    let origin = (32.0, 38.0);
    let point = (78.0, 13.0);
    let x_projection = (point.0, origin.1);
    let y_projection = (origin.0, point.1);
    sketch.guide((15.0, origin.1), (102.0, origin.1));
    sketch.guide((origin.0, 6.0), (origin.0, 44.0));
    sketch.guide(x_projection, point);
    sketch.guide(y_projection, point);
    sketch.point(point, "P", crate::help::drawing::LabelPosition::Above);
    let (tip, label_at) = match axis {
        Axis::X => (x_projection, (56.0, 47.0)),
        Axis::Y => (y_projection, (19.0, 26.0)),
    };
    measurement(sketch, origin, tip, &format!("P{suffix}"), label_at);
}

fn measurement(sketch: &Sketch, start: Point, end: Point, label: &str, label_at: Point) {
    sketch.line(start, end);
    sketch.dot(start);
    sketch.dot(end);
    sketch.label(label_at, label, Align2::CENTER_CENTER);
}
