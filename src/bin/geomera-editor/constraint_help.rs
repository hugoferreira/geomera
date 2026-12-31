mod cards;
pub(super) mod sketch;
mod syntax;

use crate::icons::Icon;
use eframe::egui::{
    self, Context, Frame, RichText, Sense, Stroke, TextStyle, Ui, Vec2,
    text::{LayoutJob, TextFormat},
};
use egui_pop_core::theme::Tokens;
use egui_pop_editors::tokens::EditorTokens;
use geomera::ConstraintSource;

const WIDTH: f32 = 406.0;

pub(super) fn operand_syntax(kind: geomera::ConstraintKind) -> &'static str {
    use geomera::ConstraintKind as Kind;
    let syntax = cards::get(kind).syntax;
    if matches!(kind, Kind::Horizontal | Kind::Vertical | Kind::Collinear) {
        syntax
    } else {
        syntax.lines().next().unwrap_or_default()
    }
}

pub(super) fn syntax_layout(ui: &Ui, tokens: &Tokens, source: &str) -> LayoutJob {
    syntax_layout_with_entities(ui, tokens, source, |_| None)
}

pub(super) fn syntax_layout_with_entities(
    ui: &Ui,
    tokens: &Tokens,
    source: &str,
    entity: impl Fn(&str) -> Option<geomera::SourceEntityKind>,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    syntax::append_with_entities(
        &mut job,
        source,
        ui.style(),
        &EditorTokens::of(ui.ctx()),
        tokens.text.default,
        entity,
    );
    job
}

pub(super) fn width(ctx: &Context) -> f32 {
    WIDTH.min((ctx.content_rect().width() - 32.0).max(1.0))
}

pub(super) fn header(
    ui: &mut Ui,
    tokens: &Tokens,
    title: &str,
    subtitle: &str,
    glyph: impl FnOnce(&egui::Painter, egui::Rect, egui::Color32),
) {
    ui.horizontal(|ui| {
        let (response, painter) = ui.allocate_painter(Vec2::splat(48.0), Sense::hover());
        painter.rect_filled(response.rect, tokens.radius.widget, tokens.accent.subtle);
        glyph(&painter, response.rect.shrink(4.0), tokens.accent.default);
        ui.vertical(|ui| {
            ui.label(
                RichText::new(title)
                    .size(21.0)
                    .strong()
                    .color(tokens.text.strong),
            );
            ui.weak(subtitle);
        });
    });
}

struct Card {
    description: &'static str,
    syntax: &'static str,
    example: &'static str,
}

pub(super) fn show(ui: &mut Ui, tokens: &Tokens, source: &ConstraintSource) {
    let card = cards::get(source.kind);
    let editor_colors = EditorTokens::of(ui.ctx());
    ui.set_width(width(ui.ctx()));
    ui.spacing_mut().item_spacing.y = 7.0;

    let status = match (source.disabled, source.soft) {
        (true, true) => "Disabled soft constraint",
        (true, false) => "Disabled hard constraint",
        (false, true) => "Soft constraint",
        (false, false) => "Hard constraint",
    };
    header(
        ui,
        tokens,
        source.kind.label(),
        status,
        |painter, rect, ink| {
            Icon::Constraint(source.kind).paint(painter, rect, ink);
        },
    );
    ui.add(egui::Label::new(card.description).wrap());
    inset(tokens).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let syntax = syntax_layout(ui, tokens, card.syntax);
        ui.add(egui::Label::new(syntax).wrap());
    });
    let mut example = LayoutJob::default();
    example.append(
        if card.example.contains('\n') {
            "Example\n"
        } else {
            "Example  "
        },
        0.0,
        TextFormat::simple(TextStyle::Body.resolve(ui.style()), tokens.text.strong),
    );
    syntax::append(
        &mut example,
        card.example,
        ui.style(),
        &editor_colors,
        tokens.text.default,
    );
    ui.add(egui::Label::new(example).wrap());
    sketch::show(ui, tokens, source.kind);
}

pub(super) fn inset(tokens: &Tokens) -> Frame {
    Frame::new()
        .fill(tokens.surface.sunken)
        .stroke(Stroke::new(1.0, tokens.border.default))
        .corner_radius(tokens.radius.widget)
        .inner_margin(8.0)
}
