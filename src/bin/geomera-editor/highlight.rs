use egui_pop_editors::buffer::Buffer;
use egui_pop_editors::highlight::{Highlighter, Kind, Run, Runs};
use std::ops::Range;

pub(super) struct SketchHighlighter;

impl Highlighter for SketchHighlighter {
    fn name(&self) -> String {
        "Geomera".into()
    }

    fn edited(&mut self, _: usize) {}

    fn highlight(&mut self, buffer: &Buffer, lines: Range<usize>, _: usize) -> Vec<Option<Runs>> {
        lines
            .map(|index| Some(highlight_line(buffer.line(index))))
            .collect()
    }
}

fn highlight_line(line: &str) -> Runs {
    geomera::source_highlights(line)
        .map(|span| match span {
            geomera::SourceHighlight::Keyword(bytes) => Run {
                bytes,
                kind: Kind::Keyword,
            },
            geomera::SourceHighlight::Comment(bytes) => Run {
                bytes,
                kind: Kind::Comment,
            },
        })
        .collect::<Vec<_>>()
        .into()
}
