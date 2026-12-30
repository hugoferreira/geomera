use egui_pop_editors::EditorState;
use egui_pop_editors::buffer::{Change, Pos};
use egui_pop_editors::history::EditKind;
use egui_pop_editors::model::Why;
use geomera::{PointPositionSource, PointPositionTarget, Position, SourceSpan};

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
}

impl Axis {
    fn value(self, point: Position) -> f64 {
        match self {
            Self::X => point.x,
            Self::Y => point.y,
        }
    }
}

fn literal(targets: &[PointPositionTarget]) -> Option<&SourceSpan> {
    match targets {
        [target] => target.literal.as_ref(),
        _ => None,
    }
}

pub(super) fn editable_axes(position: &PointPositionSource) -> [bool; 2] {
    [&position.x, &position.y].map(|targets| literal(targets).is_some())
}

struct Coordinate {
    axis: Axis,
    start: Pos,
    original: String,
    draft: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Precision {
    Pointer(usize),
    Grid(usize),
}

/// Provisional text for one gesture. The original editor keeps its undo history
/// until release, when the changed coordinates are committed together.
pub(super) struct PointDrag {
    pub id: u64,
    pub source_revision: u64,
    pub draft: EditorState,
    coordinates: Vec<Coordinate>,
    start: Position,
    last_target: Option<Position>,
    precision: Precision,
}

impl PointDrag {
    pub fn new(
        id: u64,
        source: &EditorState,
        position: &PointPositionSource,
        start: Position,
        precision: Precision,
    ) -> Option<Self> {
        let mut coordinates = [(Axis::X, &position.x), (Axis::Y, &position.y)]
            .into_iter()
            .filter_map(|(axis, targets)| {
                let span = literal(targets)?;
                let line = source.lines(span.line, span.line + 1);
                let original = line.get(span.bytes.clone())?.to_owned();
                Some(Coordinate {
                    axis,
                    start: Pos::new(span.line, line.get(..span.bytes.start)?.chars().count()),
                    draft: original.clone(),
                    original,
                })
            })
            .collect::<Vec<_>>();
        if coordinates.is_empty() {
            return None;
        }
        // Descending ranges remain valid when the coordinate on the same row changes width.
        coordinates.sort_by_key(|coordinate| std::cmp::Reverse(coordinate.start));
        let draft = super::source_editor::draft(source);
        Some(Self {
            id,
            source_revision: source.version(),
            draft,
            coordinates,
            start,
            last_target: None,
            precision,
        })
    }

    pub fn update(&mut self, position: Position) -> bool {
        if self.last_target == Some(position) {
            return false;
        }
        self.last_target = Some(position);
        let mut changes = Vec::new();
        let mut previous_line = None;
        let mut offset = 0;
        for coordinate in self.coordinates.iter_mut().rev() {
            if previous_line != Some(coordinate.start.line) {
                previous_line = Some(coordinate.start.line);
                offset = 0;
            }
            let start = Pos::new(
                coordinate.start.line,
                coordinate.start.col.saturating_add_signed(offset),
            );
            offset += coordinate.draft.len() as isize - coordinate.original.len() as isize;
            let value = coordinate.axis.value(position);
            let original = coordinate.axis.value(self.start);
            if !value.is_finite() {
                continue;
            }
            let text = match self.precision {
                Precision::Pointer(_) if value == original => coordinate.original.clone(),
                Precision::Pointer(digits) | Precision::Grid(digits) => number(value, digits),
            };
            if text != coordinate.draft {
                changes.push(replace(start, &coordinate.draft, &text));
                coordinate.draft = text;
            }
        }
        if changes.is_empty() {
            return false;
        }
        changes.reverse();
        self.draft
            .edit(None, changes, Why::Edit(EditKind::External), None, "canvas")
            .expect("a local edit without application hooks cannot be refused");
        true
    }

    pub fn finish(self, source: &EditorState) -> bool {
        if self.source_revision != source.version() {
            return false;
        }
        let changes: Vec<_> = self
            .coordinates
            .iter()
            .filter(|coordinate| coordinate.original != coordinate.draft)
            .map(|coordinate| replace(coordinate.start, &coordinate.original, &coordinate.draft))
            .collect();
        if changes.is_empty() {
            return false;
        }
        source
            .edit(None, changes, Why::Edit(EditKind::External), None, "canvas")
            .expect("a local edit without application hooks cannot be refused");
        true
    }
}

fn replace(start: Pos, old: &str, new: &str) -> Change {
    Change::new(
        start,
        Pos::new(start.line, start.col + old.chars().count()),
        new,
    )
}

fn number(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ambiguous_axis_leaves_the_unique_axis_editable() {
        let text = "sketch example\n    point A\n    constrain\n        A.x = 2\n        prefer A.x = 3\n        prefer A.y = 5 # keep\n";
        let (_, map) = geomera::parse_with_source_map(text).unwrap();
        let targets = map.point_position(0).unwrap();
        assert_eq!(editable_axes(targets), [false, true]);
        let source = EditorState::new("test", text);
        let mut drag = PointDrag::new(
            1,
            &source,
            targets,
            Position { x: 2.0, y: 5.0 },
            Precision::Pointer(2),
        )
        .unwrap();
        assert!(drag.update(Position { x: 9.0, y: -7.0 }));
        assert!(drag.finish(&source));
        assert_eq!(source.text(), text.replace("A.y = 5", "A.y = -7"));
    }

    #[test]
    fn snapping_updates_soft_targets_even_when_one_solved_coordinate_is_already_on_grid() {
        let text = "sketch test\n    point A\n    constrain\n        prefer A = (4, 7)\n";
        let (_, map) = geomera::parse_with_source_map(text).unwrap();
        let source = EditorState::new("test", text);
        let mut drag = PointDrag::new(
            1,
            &source,
            map.point_position(0).unwrap(),
            Position { x: 5.0, y: 7.0 },
            Precision::Grid(2),
        )
        .unwrap();
        let site = Position { x: 5.0, y: 10.0 };
        assert!(drag.update(site));
        assert!(!drag.update(site));
        assert!(drag.finish(&source));
        assert_eq!(source.text(), text.replace("(4, 7)", "(5, 10)"));
    }
}
