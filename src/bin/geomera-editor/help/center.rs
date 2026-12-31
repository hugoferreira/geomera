use super::{
    Card, Footnote, Snippet,
    drawing::{self, LabelPosition},
};
use eframe::egui::{Painter, Rect};
use egui_pop_core::theme::Tokens;

pub(super) fn card() -> Card {
    Card {
        title: ".center",
        subtitle: "Point reference",
        description: "Use the center of a circle, circular arc, ellipse, or hyperbola wherever a point reference is accepted.",
        syntax: Snippet::new("H.center = A\non H.center X").with_entities(&["A"], &["H"]),
        footnote: Footnote::Note("These examples place the center at A or on the X axis."),
    }
}

pub(super) fn preview(painter: &Painter, rect: Rect, tokens: &Tokens) {
    let sketch = drawing::gridded_sketch(painter, rect, tokens);
    let center = (60.0, 24.0);
    sketch.circle(center, 22.0);
    sketch.point(center, "H.center", LabelPosition::Below);
}
