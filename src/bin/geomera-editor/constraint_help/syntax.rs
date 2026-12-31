use eframe::egui::{
    Color32, Style, TextStyle,
    text::{LayoutJob, TextFormat},
};
use egui_pop_editors::tokens::EditorTokens;
use geomera::SourceEntityKind;

pub(super) fn append(
    job: &mut LayoutJob,
    source: &str,
    style: &Style,
    colors: &EditorTokens,
    text_color: Color32,
) {
    append_with_entities(job, source, style, colors, text_color, |_| None);
}

pub(super) fn append_with_entities(
    job: &mut LayoutJob,
    source: &str,
    style: &Style,
    colors: &EditorTokens,
    text_color: Color32,
    entity: impl Fn(&str) -> Option<SourceEntityKind>,
) {
    let font_id = TextStyle::Monospace.resolve(style);
    let format = |color| TextFormat::simple(font_id.clone(), color);
    let plain = format(text_color);

    for (row, line) in source.split('\n').enumerate() {
        if row > 0 {
            job.append("\n", 0.0, plain.clone());
        }
        let sketch_line = mask_placeholders(line);
        let runs = crate::highlight::source_runs(&sketch_line, |name| {
            name.starts_with('_')
                .then_some(SourceEntityKind::Path)
                .or_else(|| entity(name))
        });
        let mut start = 0;
        for run in runs {
            job.append(&line[start..run.bytes.start], 0.0, plain.clone());
            job.append(&line[run.bytes.clone()], 0.0, format(colors.kind(run.kind)));
            start = run.bytes.end;
        }
        job.append(&line[start..], 0.0, plain.clone());
    }
}

fn mask_placeholders(line: &str) -> String {
    // The syntax block uses <name> for an operand. Give the source highlighter
    // an identifier of the same byte length so its spans still index the display text.
    let mut masked = line.to_owned();
    for (start, _) in line.match_indices('<') {
        let tail = &line[start + 1..];
        if tail.starts_with(|ch: char| ch.is_ascii_alphabetic())
            && let Some(end) = tail.find('>')
        {
            let bytes = start..start + end + 2;
            masked.replace_range(bytes.clone(), &"_".repeat(bytes.len()));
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
        let colors = EditorTokens::of(&ctx);
        let source = "length <segment or arc> <= 8";
        let mut job = LayoutJob::default();
        append(&mut job, source, &Style::default(), &colors, Color32::WHITE);
        assert_eq!(job.text, source);
        for (part, kind) in [
            ("length", Kind::Keyword),
            ("<segment or arc>", Kind::Type),
            ("<=", Kind::Operator),
            ("8", Kind::Number),
        ] {
            assert!(
                job.sections.iter().any(|section| {
                    &job.text[section.byte_range.start.0..section.byte_range.end.0] == part
                        && section.format.color == colors.kind(kind)
                }),
                "missing {kind:?} for {part}"
            );
        }
    }

    #[test]
    fn every_card_keeps_its_text_after_highlighting() {
        let ctx = eframe::egui::Context::default();
        let colors = EditorTokens::of(&ctx);
        let style = Style::default();
        for &kind in geomera::ConstraintKind::ALL {
            let card = super::super::cards::get(kind);
            for text in [card.syntax, card.example] {
                let mut job = LayoutJob::default();
                append(&mut job, text, &style, &colors, Color32::WHITE);
                assert_eq!(job.text, text);
            }
        }
    }
}
