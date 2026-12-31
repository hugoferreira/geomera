mod cards;
mod sketch;

use crate::icons::Icon;
use eframe::egui::{self, Context, Frame, RichText, Sense, Stroke, Ui, Vec2};
use egui_pop_core::theme::Tokens;
use geomera::ConstraintSource;

const WIDTH: f32 = 406.0;

pub(super) fn width(ctx: &Context) -> f32 {
    WIDTH.min((ctx.content_rect().width() - 32.0).max(1.0))
}

struct Card {
    description: &'static str,
    syntax: &'static str,
    example: &'static str,
}

pub(super) fn show(ui: &mut Ui, tokens: &Tokens, source: &ConstraintSource) {
    let card = cards::get(source.kind);
    ui.set_width(width(ui.ctx()));
    ui.spacing_mut().item_spacing.y = 7.0;

    ui.horizontal(|ui| {
        let (response, painter) = ui.allocate_painter(Vec2::splat(48.0), Sense::hover());
        painter.rect_filled(response.rect, tokens.radius.widget, tokens.accent.subtle);
        Icon::Constraint(source.kind).paint(
            &painter,
            response.rect.shrink(4.0),
            tokens.accent.default,
        );
        ui.vertical(|ui| {
            ui.label(
                RichText::new(source.kind.label())
                    .size(21.0)
                    .strong()
                    .color(tokens.text.strong),
            );
            let status = match (source.disabled, source.soft) {
                (true, true) => "Disabled soft constraint",
                (true, false) => "Disabled hard constraint",
                (false, true) => "Soft constraint",
                (false, false) => "Hard constraint",
            };
            ui.horizontal(|ui| {
                ui.weak(status);
                ui.label(
                    RichText::new(format!("{:02}:", source.statement.line + 1))
                        .monospace()
                        .color(tokens.text.muted),
                );
            });
        });
    });
    ui.add(egui::Label::new(card.description).wrap());
    inset(tokens).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(card.syntax).monospace()).wrap());
    });
    ui.horizontal_wrapped(|ui| {
        ui.strong("Example");
        ui.label(
            RichText::new(card.example)
                .monospace()
                .color(tokens.accent.default),
        );
    });
    sketch::show(ui, tokens, source.kind);
}

fn inset(tokens: &Tokens) -> Frame {
    Frame::new()
        .fill(tokens.surface.sunken)
        .stroke(Stroke::new(1.0, tokens.border.default))
        .corner_radius(tokens.radius.widget)
        .inner_margin(8.0)
}
