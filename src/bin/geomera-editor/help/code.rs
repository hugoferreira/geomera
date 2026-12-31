use eframe::egui::{
    Color32, Context, FontId, Stroke, Style, TextStyle,
    text::{LayoutJob, TextFormat},
};
use egui_pop_core::theme::Tokens;
use egui_pop_editors::tokens::EditorTokens;
use geomera::SourceEntityKind;
use std::borrow::Cow;

#[derive(Clone, Copy)]
pub(super) struct Snippet<'a> {
    pub(super) text: &'a str,
    points: &'static [&'static str],
    paths: &'static [&'static str],
    active_operands: &'a [usize],
}

impl<'a> Snippet<'a> {
    pub(super) const fn new(text: &'a str) -> Self {
        Self {
            text,
            points: &[],
            paths: &[],
            active_operands: &[],
        }
    }

    pub(super) fn with_active_operands(self, active_operands: &'a [usize]) -> Self {
        Self {
            active_operands,
            ..self
        }
    }

    pub(super) const fn with_entities(
        self,
        points: &'static [&'static str],
        paths: &'static [&'static str],
    ) -> Self {
        Self {
            points,
            paths,
            ..self
        }
    }

    fn entity(self, name: &str) -> Option<SourceEntityKind> {
        if self.points.contains(&name) {
            Some(SourceEntityKind::Point)
        } else if self.paths.contains(&name) {
            Some(SourceEntityKind::Path)
        } else {
            None
        }
    }
}

pub(super) struct Syntax {
    font: FontId,
    colors: EditorTokens,
    text: Color32,
}

impl Syntax {
    pub(super) fn new(style: &Style, tokens: &Tokens, ctx: &Context) -> Self {
        Self {
            font: TextStyle::Monospace.resolve(style),
            colors: EditorTokens::of(ctx),
            text: tokens.text.default,
        }
    }

    pub(super) fn layout(&self, snippet: Snippet<'_>) -> LayoutJob {
        let mut job = LayoutJob::default();
        self.append(&mut job, snippet);
        job
    }

    pub(super) fn append(&self, job: &mut LayoutJob, snippet: Snippet<'_>) {
        let format = |color| TextFormat::simple(self.font.clone(), color);
        let plain = format(self.text);
        let mut operand = 0;
        for (row, line) in snippet.text.split('\n').enumerate() {
            if row != 0 {
                job.append("\n", 0.0, plain.clone());
            }
            let masked = mask_placeholders(line);
            let runs = crate::highlight::source_runs(&masked, |name| {
                if name.bytes().all(|byte| byte == b'_') {
                    Some(SourceEntityKind::Path)
                } else {
                    snippet.entity(name)
                }
            });
            let mut start = 0;
            for run in runs {
                job.append(&line[start..run.bytes.start], 0.0, plain.clone());
                let text = &line[run.bytes.clone()];
                let mut format = format(self.colors.kind(run.kind));
                if text.starts_with('<') && text.ends_with('>') {
                    if snippet.active_operands.contains(&operand) {
                        format.underline = Stroke::new(1.0, format.color);
                    }
                    operand += 1;
                }
                job.append(text, 0.0, format);
                start = run.bytes.end;
            }
            job.append(&line[start..], 0.0, plain.clone());
        }
    }
}

fn mask_placeholders(line: &str) -> Cow<'_, str> {
    // The syntax block uses <name> for an operand. Give the source highlighter
    // an identifier of the same byte length so its spans still index the display text.
    let mut masked = Cow::Borrowed(line);
    for (start, _) in line.match_indices('<') {
        let tail = &line[start + 1..];
        if tail.starts_with(|ch: char| ch.is_ascii_alphabetic())
            && let Some(end) = tail.find('>')
        {
            let bytes = start..start + end + 2;
            masked
                .to_mut()
                .replace_range(bytes.clone(), &"_".repeat(bytes.len()));
        }
    }
    masked
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_pop_editors::highlight::Kind;

    #[test]
    fn templates_use_source_colors_and_keep_comparison_operators() {
        let ctx = eframe::egui::Context::default();
        let syntax = Syntax::new(&Style::default(), &Tokens::of(&ctx), &ctx);
        let source = "length <segment or arc> <= 8";
        let job = syntax.layout(Snippet::new(source));
        assert_eq!(job.text, source);
        for (part, kind) in [
            ("length", Kind::Keyword),
            ("<segment or arc>", Kind::Type),
            ("<=", Kind::Operator),
            ("8", Kind::Number),
        ] {
            let byte = source.find(part).unwrap();
            assert_eq!(
                job.format_at_byte(byte.into()).color,
                syntax.colors.kind(kind),
                "{part}"
            );
        }
    }

    #[test]
    fn active_operands_use_the_same_placeholder_spans_across_rows() {
        let ctx = eframe::egui::Context::default();
        let syntax = Syntax::new(&Style::default(), &Tokens::of(&ctx), &ctx);
        let source = "midpoint(<first>, <second>)\nmidpoint(<arc>)";
        let job = syntax.layout(Snippet::new(source).with_active_operands(&[0, 2]));
        for (operand, width) in [("<first>", 1.0), ("<second>", 0.0), ("<arc>", 1.0)] {
            let byte = source.find(operand).unwrap();
            assert_eq!(job.format_at_byte(byte.into()).underline.width, width);
        }
    }

    #[test]
    fn every_card_keeps_its_text_after_highlighting() {
        let ctx = eframe::egui::Context::default();
        let syntax = Syntax::new(&Style::default(), &Tokens::of(&ctx), &ctx);
        for &kind in geomera::ConstraintKind::ALL {
            let card = super::super::constraint::card(kind, "");
            let super::super::Footnote::Example(example) = card.footnote else {
                unreachable!()
            };
            for code in [card.syntax, Snippet::new(example)] {
                assert_eq!(syntax.layout(code).text, code.text);
            }
        }
    }
}
