//! Illustrated editor help and the syntax snippets shared with completion.
mod builtin;
mod code;
mod constraint;
mod declaration;
mod drawing;
mod hover;
mod property;

use crate::icons::Icon;
use builtin::Builtin;
use code::{Snippet, Syntax};
use eframe::egui::{
    Context, Frame, Label, RichText, Sense, Stroke, TextStyle, Ui, Vec2,
    text::{LayoutJob, TextFormat},
};
use egui_pop_core::theme::Tokens;
use geomera::{ConstraintKind, ConstraintSource};
use property::Property;

pub(super) use constraint::operand_syntax;
pub(super) use declaration::{Declaration, label as declaration_label};
pub(super) use hover::SourceHover;

const WIDTH: f32 = 406.0;
const ICON_SIZE: f32 = 48.0;

pub(super) fn width(ctx: &Context) -> f32 {
    WIDTH.min((ctx.content_rect().width() - 32.0).max(1.0))
}

pub(super) fn syntax_layout(
    ui: &Ui,
    tokens: &Tokens,
    source: &str,
    active_operands: &[usize],
) -> LayoutJob {
    Syntax::new(ui.style(), tokens, ui.ctx())
        .layout(Snippet::new(source).with_active_operands(active_operands))
}

pub(super) fn inset(tokens: &Tokens) -> Frame {
    Frame::new()
        .fill(tokens.surface.sunken)
        .stroke(Stroke::new(1.0, tokens.border.default))
        .corner_radius(tokens.radius.widget)
        .inner_margin(8.0)
}

pub(super) fn show_constraint(ui: &mut Ui, tokens: &Tokens, source: &ConstraintSource) {
    Topic::from(source).show(ui, tokens);
}

struct Card {
    title: &'static str,
    subtitle: &'static str,
    description: &'static str,
    syntax: Snippet<'static>,
    footnote: Footnote,
}

enum Footnote {
    None,
    Note(&'static str),
    Example(&'static str),
}

/// The source hover and canvas marker select the same card through this value.
#[derive(Clone, Copy)]
enum Topic {
    Constraint {
        kind: ConstraintKind,
        soft: bool,
        disabled: bool,
    },
    Declaration(Declaration),
    Builtin(Builtin),
    Property(&'static Property),
}

impl From<&ConstraintSource> for Topic {
    fn from(source: &ConstraintSource) -> Self {
        Self::Constraint {
            kind: source.kind,
            soft: source.soft,
            disabled: source.disabled,
        }
    }
}

impl Topic {
    fn card(self) -> Card {
        match self {
            Self::Constraint {
                kind,
                soft,
                disabled,
            } => {
                let status = match (disabled, soft) {
                    (true, true) => "Disabled soft constraint",
                    (true, false) => "Disabled hard constraint",
                    (false, true) => "Soft constraint",
                    (false, false) => "Hard constraint",
                };
                constraint::card(kind, status)
            }
            Self::Declaration(kind) => declaration::card(kind),
            Self::Builtin(kind) => kind.card(),
            Self::Property(property) => property.card(),
        }
    }

    fn show(self, ui: &mut Ui, tokens: &Tokens) {
        let card = self.card();
        ui.set_width(width(ui.ctx()));
        ui.spacing_mut().item_spacing.y = 7.0;
        let syntax = Syntax::new(ui.style(), tokens, ui.ctx());

        ui.horizontal(|ui| {
            let (response, painter) = ui.allocate_painter(Vec2::splat(ICON_SIZE), Sense::hover());
            painter.rect_filled(response.rect, tokens.radius.widget, tokens.accent.subtle);
            let rect = response.rect.shrink(4.0);
            let ink = tokens.accent.default;
            match self {
                Self::Constraint { kind, .. } => Icon::Constraint(kind).paint(&painter, rect, ink),
                Self::Declaration(kind) => Icon::Declaration(kind).paint(&painter, rect, ink),
                Self::Builtin(kind) => kind.icon(&painter, rect, ink, tokens),
                Self::Property(property) => property.illustration.icon().paint(&painter, rect, ink),
            }
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(card.title)
                        .size(21.0)
                        .strong()
                        .color(tokens.text.strong),
                );
                ui.weak(card.subtitle);
            });
        });
        ui.add(Label::new(card.description).wrap());
        inset(tokens).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(Label::new(syntax.layout(card.syntax)).wrap());
        });
        match card.footnote {
            Footnote::None => {}
            Footnote::Note(note) => {
                ui.add(Label::new(RichText::new(note).color(tokens.text.muted)).wrap());
            }
            Footnote::Example(code) => {
                let mut example = LayoutJob::default();
                let caption = if code.contains('\n') {
                    "Example\n"
                } else {
                    "Example  "
                };
                example.append(
                    caption,
                    0.0,
                    TextFormat::simple(TextStyle::Body.resolve(ui.style()), tokens.text.strong),
                );
                syntax.append(&mut example, Snippet::new(code));
                ui.add(Label::new(example).wrap());
            }
        }
        drawing::preview(ui, tokens, |painter, rect| match self {
            Self::Constraint { kind, .. } => constraint::preview(kind, painter, rect, tokens),
            Self::Declaration(kind) => declaration::preview(kind, painter, rect, tokens),
            Self::Builtin(kind) => kind.preview(painter, rect, tokens),
            Self::Property(property) => {
                property
                    .illustration
                    .preview(property.title, painter, rect, tokens)
            }
        });
    }
}
