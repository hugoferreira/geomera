use egui_pop_editors::buffer::Buffer;
use egui_pop_editors::highlight::{Highlighter, Kind, Run, Runs};
use std::collections::HashMap;
use std::ops::Range;

const MAX_LINES: usize = 512;
const MAX_TEXT_BYTES: usize = 128 * 1024;
const MAX_LINE_BYTES: usize = 4 * 1024;

#[derive(Default)]
pub(super) struct SketchHighlighter {
    lines: HashMap<Box<str>, Runs>,
    text_bytes: usize,
}

impl Highlighter for SketchHighlighter {
    fn name(&self) -> String {
        "Geomera".into()
    }

    // Highlighting is line-local. Edits, folding, and row shifts leave every
    // entry with identical text valid.
    fn edited(&mut self, _: usize) {}

    fn highlight(&mut self, buffer: &Buffer, lines: Range<usize>, _: usize) -> Vec<Option<Runs>> {
        lines
            .map(|index| {
                let line = buffer.line(index);
                if let Some(runs) = self.lines.get(line) {
                    return Some(runs.clone());
                }
                let runs = highlight_line(line);
                if line.len() <= MAX_LINE_BYTES {
                    if self.lines.len() >= MAX_LINES
                        || self.text_bytes + line.len() > MAX_TEXT_BYTES
                    {
                        self.lines.clear();
                        self.text_bytes = 0;
                    }
                    self.lines.insert(line.into(), runs.clone());
                    self.text_bytes += line.len();
                }
                Some(runs)
            })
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
            geomera::SourceHighlight::Declaration(bytes) => Run {
                bytes,
                kind: Kind::Type,
            },
            geomera::SourceHighlight::Number(bytes) => Run {
                bytes,
                kind: Kind::Number,
            },
            geomera::SourceHighlight::Property(bytes) => Run {
                bytes,
                kind: Kind::Function,
            },
            geomera::SourceHighlight::Operator(bytes) => Run {
                bytes,
                kind: Kind::Operator,
            },
        })
        .collect::<Vec<_>>()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_pop_editors::buffer::{Change, Pos};
    use std::sync::Arc;

    #[test]
    fn changing_and_shifting_rows_reuses_runs_for_identical_text() {
        let mut highlighter = SketchHighlighter::default();
        let mut buffer = Buffer::from_text("sketch example\n    point A\n    point B");
        let original = highlighter.highlight(&buffer, 0..3, 500);
        buffer.apply(&Change::new(
            Pos::new(1, 0),
            Pos::new(2, 0),
            "# inserted\n    point C\n",
        ));
        highlighter.edited(1);
        let current = highlighter.highlight(&buffer, 0..4, 500);
        let runs = |row: &Option<Runs>| row.clone().unwrap();
        assert!(Arc::ptr_eq(&runs(&original[0]), &runs(&current[0])));
        assert!(Arc::ptr_eq(&runs(&original[2]), &runs(&current[3])));
        assert!(!Arc::ptr_eq(&runs(&original[1]), &runs(&current[2])));
    }
}
