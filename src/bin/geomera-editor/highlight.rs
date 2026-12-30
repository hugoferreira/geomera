use egui_pop_editors::buffer::Buffer;
use egui_pop_editors::highlight::{Highlighter, Kind, Run, Runs};
use smallvec::SmallVec;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

const GENERATION_LINES: usize = 256;
const GENERATION_TEXT_BYTES: usize = 64 * 1024;
const MAX_LINE_BYTES: usize = 4 * 1024;
const ROW_SLOTS: usize = 128;

#[derive(Default)]
struct Generation {
    lines: HashMap<Arc<str>, Runs>,
    text_bytes: usize,
}

type CachedLine = (Arc<str>, Runs);

pub(super) struct SketchHighlighter {
    recent: Generation,
    previous: Generation,
    rows: Box<[Option<CachedLine>]>,
}

impl Default for SketchHighlighter {
    fn default() -> Self {
        Self {
            recent: Generation::default(),
            previous: Generation::default(),
            rows: vec![None; ROW_SLOTS].into_boxed_slice(),
        }
    }
}

impl SketchHighlighter {
    fn runs(&mut self, index: usize, line: &str) -> Runs {
        let slot = index % ROW_SLOTS;
        if let Some((text, runs)) = &self.rows[slot]
            && text.as_ref() == line
        {
            return Arc::clone(runs);
        }
        if let Some((text, runs)) = self
            .recent
            .lines
            .get_key_value(line)
            .or_else(|| self.previous.lines.get_key_value(line))
        {
            self.rows[slot] = Some((Arc::clone(text), Arc::clone(runs)));
            return Arc::clone(runs);
        }
        let runs = highlight_line(line);
        if line.len() <= MAX_LINE_BYTES {
            if self.recent.lines.len() == GENERATION_LINES
                || self.recent.text_bytes + line.len() > GENERATION_TEXT_BYTES
            {
                // Retain one generation after rollover so scrolling back does not
                // retokenize both sides of a cache boundary.
                std::mem::swap(&mut self.recent, &mut self.previous);
                self.recent.lines.clear();
                self.recent.text_bytes = 0;
                self.rows.fill(None);
            }
            let text: Arc<str> = Arc::from(line);
            self.recent.text_bytes += line.len();
            self.recent
                .lines
                .insert(Arc::clone(&text), Arc::clone(&runs));
            self.rows[slot] = Some((text, Arc::clone(&runs)));
        }
        runs
    }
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
            .map(|index| Some(self.runs(index, buffer.line(index))))
            .collect()
    }
}

fn highlight_line(line: &str) -> Runs {
    let runs: SmallVec<[Run; 16]> = geomera::source_highlights(line)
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
        .collect();
    Arc::from(runs.as_slice())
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

    #[test]
    fn cache_rollover_retains_recently_visible_lines() {
        let mut highlighter = SketchHighlighter::default();
        let source = (0..GENERATION_LINES + 1)
            .map(|index| format!("    point P{index}"))
            .collect::<Vec<_>>()
            .join("\n");
        let buffer = Buffer::from_text(&source);
        let original = highlighter.highlight(&buffer, 0..GENERATION_LINES, 500);
        highlighter.highlight(&buffer, GENERATION_LINES..GENERATION_LINES + 1, 500);
        let returned = highlighter.highlight(&buffer, 0..1, 500);
        assert!(Arc::ptr_eq(
            original[0].as_ref().unwrap(),
            returned[0].as_ref().unwrap()
        ));
    }
}
