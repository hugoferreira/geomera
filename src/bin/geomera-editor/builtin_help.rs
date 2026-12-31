use crate::{constraint_help, icons::Icon};
use eframe::egui::{Align2, FontId, Label, Painter, Rect, Sense, Stroke, Ui, pos2, vec2};
use egui_pop_core::theme::Tokens;
use geomera::{SourceEntityKind, SourceHighlight};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Builtin {
    Origin,
    XAxis,
    YAxis,
}

impl Builtin {
    pub(super) fn at(line: &str, byte: usize) -> Option<Self> {
        let code = line.split('#').next()?;
        if !code.contains(['X', 'Y']) && !code.contains("origin") {
            return None;
        }
        // Treat the sketch header as a name. The cards apply to references in the body.
        let mut words = code.split_whitespace();
        if matches!(
            (words.next(), words.next()),
            (Some("sketch"), Some("X" | "Y" | "origin"))
        ) {
            return None;
        }
        geomera::source_highlights(code).find_map(|highlight| {
            let (kind, span) = match highlight {
                SourceHighlight::XAxis(span) => (Self::XAxis, span),
                SourceHighlight::YAxis(span) => (Self::YAxis, span),
                SourceHighlight::Point(span) if &code[span.start..span.end] == "origin" => {
                    (Self::Origin, span)
                }
                _ => return None,
            };
            (span.contains(&byte) || span.end == byte).then_some(kind)
        })
    }

    pub(super) fn show(self, ui: &mut Ui, tokens: &Tokens) {
        let (title, subtitle, description, syntax) = match self {
            Self::Origin => (
                "Origin",
                "Built-in point reference",
                "The origin is the point (0, 0) where the X and Y axes cross. Use it as a point reference without declaring it.",
                "A = origin\ndistance A origin = 10",
            ),
            Self::XAxis => (
                "X axis",
                "Built-in sketch axis",
                "The horizontal axis through the origin. Points on X have Y coordinate 0. Positive X points right.",
                "on P X\ndistance A B along X = 10\nsymmetric A B about X",
            ),
            Self::YAxis => (
                "Y axis",
                "Built-in sketch axis",
                "The vertical axis through the origin. Points on Y have X coordinate 0. Positive Y points up.",
                "on P Y\ndistance A B along Y = 10\nsymmetric A B about Y",
            ),
        };
        ui.set_width(constraint_help::width(ui.ctx()));
        ui.spacing_mut().item_spacing.y = 7.0;
        constraint_help::header(ui, tokens, title, subtitle, |painter, rect, ink| {
            if self == Self::Origin {
                Icon::Origin.paint(painter, rect, ink);
            } else {
                self.axes(painter, rect.shrink(6.0), tokens);
            }
        });
        ui.add(Label::new(description).wrap());
        constraint_help::inset(tokens).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let code = constraint_help::syntax_layout_with_entities(ui, tokens, syntax, |name| {
                matches!(name, "A" | "B" | "P").then_some(SourceEntityKind::Point)
            });
            ui.add(Label::new(code).wrap());
        });
        self.sketch(ui, tokens);
    }

    fn axes(self, painter: &Painter, rect: Rect, tokens: &Tokens) {
        let center = rect.center();
        let stroke = |axis, color| {
            if self == axis {
                Stroke::new(2.0, color)
            } else {
                Stroke::new(1.0, tokens.surface.sunken.lerp_to_gamma(color, 0.55))
            }
        };
        let x = stroke(Self::XAxis, tokens.status.danger);
        let y = stroke(Self::YAxis, tokens.status.success);
        painter.hline(rect.x_range(), center.y, x);
        painter.vline(center.x, rect.y_range(), y);
        match self {
            Self::XAxis => {
                let tip = pos2(rect.right(), center.y);
                for offset in [vec2(-5.0, -3.0), vec2(-5.0, 3.0)] {
                    painter.line_segment([tip, tip + offset], x);
                }
            }
            Self::YAxis => {
                let tip = pos2(center.x, rect.top());
                for offset in [vec2(-3.0, 5.0), vec2(3.0, 5.0)] {
                    painter.line_segment([tip, tip + offset], y);
                }
            }
            Self::Origin => {}
        }
        painter.circle_filled(center, 3.0, tokens.accent.default);
    }

    fn sketch(self, ui: &mut Ui, tokens: &Tokens) {
        constraint_help::inset(tokens)
            .inner_margin(0.0)
            .show(ui, |ui| {
                let (response, painter) =
                    ui.allocate_painter(vec2(ui.available_width(), 88.0), Sense::hover());
                let rect = response.rect.shrink2(vec2(12.0, 8.0));
                let origin = rect.center();
                self.axes(&painter, rect, tokens);
                let font = FontId::monospace(11.0);
                painter.text(
                    pos2(rect.right() - 6.0, origin.y - 4.0),
                    Align2::RIGHT_BOTTOM,
                    "X",
                    font.clone(),
                    tokens.status.danger,
                );
                painter.text(
                    pos2(origin.x + 8.0, rect.top()),
                    Align2::LEFT_TOP,
                    "Y",
                    font.clone(),
                    tokens.status.success,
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_help_uses_the_hovered_reference() {
        use Builtin::*;
        for (source, token, expected) in [
            ("    A = origin", "origin", Some(Origin)),
            ("    on origin Edge", "origin", Some(Origin)),
            ("    origin.x = 0", "origin", Some(Origin)),
            ("    origin.x = 0", "x", None),
            ("sketch origin", "origin", None),
            ("    A = my_origin", "origin", None),
            ("    A = B # origin", "origin", None),
            ("    on P X", "X", Some(XAxis)),
            ("    on P Y", "Y", Some(YAxis)),
            ("    distance A B along X = 10", "X", Some(XAxis)),
            ("    symmetric A B about Y", "Y", Some(YAxis)),
            ("    A.x = 0", "x", None),
            ("sketch X", "X", None),
            ("sketch Y#name", "Y", None),
            ("    on P AxisY", "Y", None),
            ("    A = B # X", "X", None),
        ] {
            let byte = source.find(token).unwrap();
            assert_eq!(Builtin::at(source, byte), expected, "{source}");
            assert_eq!(
                Builtin::at(source, byte + token.len()),
                expected,
                "{source}"
            );
        }
    }
}
