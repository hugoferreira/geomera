use crate::{constraint_help, icons::Icon};
use eframe::egui::{Align2, FontId, Label, Sense, Stroke, Ui, pos2, vec2};
use egui_pop_core::theme::Tokens;
use geomera::{SourceEntityKind, SourceHighlight};

pub(super) fn at(line: &str, byte: usize) -> bool {
    line.contains("origin")
        && geomera::source_highlights(line).any(|highlight| {
            matches!(highlight, SourceHighlight::Point(span)
                if (span.contains(&byte) || span.end == byte) && &line[span.start..span.end] == "origin")
        })
}

pub(super) fn show(ui: &mut Ui, tokens: &Tokens) {
    ui.set_width(constraint_help::width(ui.ctx()));
    ui.spacing_mut().item_spacing.y = 7.0;
    constraint_help::header(
        ui,
        tokens,
        "Origin",
        "Built-in point reference",
        |painter, rect, ink| Icon::Origin.paint(painter, rect, ink),
    );
    ui.add(Label::new("The origin is the point (0, 0) where the X and Y axes cross. Use it as a point reference without declaring it.").wrap());
    constraint_help::inset(tokens).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let code = constraint_help::syntax_layout_with_entities(
            ui,
            tokens,
            "A = origin\ndistance A origin = 10",
            |name| (name == "A").then_some(SourceEntityKind::Point),
        );
        ui.add(Label::new(code).wrap());
    });
    constraint_help::inset(tokens)
        .inner_margin(0.0)
        .show(ui, |ui| {
            let (response, painter) =
                ui.allocate_painter(vec2(ui.available_width(), 88.0), Sense::hover());
            let rect = response.rect.shrink2(vec2(12.0, 8.0));
            let origin = rect.center();
            let x_color = tokens.status.danger;
            let y_color = tokens.status.success;
            let background = tokens.surface.sunken;
            painter.hline(
                rect.x_range(),
                origin.y,
                Stroke::new(1.0, background.lerp_to_gamma(x_color, 0.55)),
            );
            painter.vline(
                origin.x,
                rect.y_range(),
                Stroke::new(1.0, background.lerp_to_gamma(y_color, 0.55)),
            );
            painter.circle_filled(origin, 3.0, tokens.accent.default);
            let font = FontId::monospace(11.0);
            painter.text(
                pos2(rect.right() - 4.0, origin.y - 4.0),
                Align2::RIGHT_BOTTOM,
                "X",
                font.clone(),
                x_color,
            );
            painter.text(
                pos2(origin.x + 6.0, rect.top()),
                Align2::LEFT_TOP,
                "Y",
                font.clone(),
                y_color,
            );
            painter.text(
                origin + vec2(7.0, 7.0),
                Align2::LEFT_TOP,
                "(0, 0)",
                font,
                tokens.text.strong,
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_help_follows_the_point_reference() {
        for (source, token, expected) in [
            ("    A = origin", "origin", true),
            ("    on origin Edge", "origin", true),
            ("    origin.x = 0", "origin", true),
            ("    origin.x = 0", "x", false),
            ("sketch origin", "origin", false),
            ("    A = my_origin", "origin", false),
            ("    A = B # origin", "origin", false),
        ] {
            let byte = source.find(token).unwrap();
            assert_eq!(at(source, byte), expected, "{source}");
            assert_eq!(at(source, byte + token.len()), expected, "{source}");
        }
    }
}
