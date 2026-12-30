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
    let comment = line.find('#').unwrap_or(line.len());
    let code = &line[..comment];
    let mut runs = Vec::new();
    let mut rest = code;
    let mut offset = 0;
    // The first two words cover declarations and their construction/prefer prefixes.
    for _ in 0..2 {
        let trimmed = rest.trim_start();
        offset += rest.len() - trimmed.len();
        let Some(word) = trimmed.split_whitespace().next() else {
            break;
        };
        if matches!(
            word,
            "sketch"
                | "units"
                | "point"
                | "line"
                | "circle"
                | "construction"
                | "constrain"
                | "render"
                | "prefer"
                | "horizontal"
                | "vertical"
                | "parallel"
                | "perpendicular"
                | "length"
                | "distance"
                | "angle"
                | "on"
                | "collinear"
                | "symmetric"
                | "tangent"
                | "gap"
                | "fix"
                | "rigid"
                | "dimensions"
        ) {
            runs.push(Run {
                bytes: offset..offset + word.len(),
                kind: Kind::Keyword,
            });
        }
        if !matches!(word, "construction" | "prefer") {
            break;
        }
        offset += word.len();
        rest = &trimmed[word.len()..];
    }
    if comment < line.len() {
        runs.push(Run {
            bytes: comment..line.len(),
            kind: Kind::Comment,
        });
    }
    runs.into()
}
