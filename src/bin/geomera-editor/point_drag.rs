use egui_pop_editors::EditorState;
use egui_pop_editors::buffer::{Change, Pos};
use egui_pop_editors::history::EditKind;
use egui_pop_editors::model::Why;
use geomera::{PointPositionTarget, Position, SourceEntity, SourceMap, SourceSpan};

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

fn targets(map: &SourceMap, point: usize) -> [&[PointPositionTarget]; 2] {
    map.point_position(point)
        .map_or([&[], &[]], |position| [&position.x, &position.y])
}

pub(super) fn editable_axes(map: &SourceMap, point: usize) -> [bool; 2] {
    let targets = targets(map, point);
    let placement = placement_axes(map, point);
    let ellipse_axes = map.ellipse_drag_axes(point);
    [0, 1].map(|axis| ellipse_axes[axis] && (literal(targets[axis]).is_some() || placement[axis]))
}

fn placement_axes(map: &SourceMap, point: usize) -> [bool; 2] {
    let mobility = map.point_mobility(point);
    let targets = targets(map, point);
    if map.soft_origin_target(point).is_some() {
        return [0, 1].map(|axis| targets[axis].len() == 1 && mobility[axis]);
    }
    let can_insert = map.constraint_insertion().is_some();
    [0, 1].map(|axis| can_insert && targets[axis].is_empty() && mobility[axis])
}

fn position_insertion(
    source: &EditorState,
    map: &SourceMap,
    point: usize,
) -> Option<(Pos, String, String)> {
    let site = map.constraint_insertion()?;
    let span = map.declaration(SourceEntity::Point(point))?;
    let declaration = source.lines(span.line, span.line + 1);
    let name = declaration.get(span.bytes.clone())?.to_owned();
    let mut prefix = String::new();
    if let Some(indent) = site.header_indent {
        prefix.push_str(&format!("\n{}constrain", " ".repeat(indent)));
    }
    prefix.push_str(&format!("\n{}", " ".repeat(site.row_indent)));
    let line = source.lines(site.after_line, site.after_line + 1);
    Some((
        Pos::new(site.after_line, line.chars().count()),
        prefix,
        name,
    ))
}

pub(super) fn can_lock(map: &SourceMap, point: usize) -> bool {
    map.constraint_insertion().is_some() && map.point_mobility(point).contains(&true)
}

pub(super) fn lock_here(
    source: &EditorState,
    map: &SourceMap,
    point: usize,
    position: Position,
) -> bool {
    let Some((at, prefix, name)) = position_insertion(source, map, point) else {
        return false;
    };
    let Position { x, y } = position;
    let row = match map.point_mobility(point) {
        [true, true] => format!("{name} = ({x}, {y})"),
        [true, false] => format!("{name}.x = {x}"),
        [false, true] => format!("{name}.y = {y}"),
        [false, false] => return false,
    };
    source
        .edit(
            None,
            vec![Change::new(at, at, prefix + &row)],
            Why::Edit(EditKind::External),
            None,
            "lock point",
        )
        .expect("a local edit without application hooks cannot be refused");
    true
}

struct Coordinate {
    axis: Axis,
    start: Pos,
    original: String,
    draft: String,
}

struct Preference {
    at: Pos,
    template: PreferenceText,
    axes: [bool; 2],
    original: String,
    draft: String,
}

enum PreferenceText {
    Insert { prefix: String, point: String },
    ReplaceOrigin,
}

impl Preference {
    fn new(source: &EditorState, map: &SourceMap, point: usize, axes: [bool; 2]) -> Option<Self> {
        if let Some(span) = map.soft_origin_target(point) {
            let line = source.lines(span.line, span.line + 1);
            let original = line.get(span.bytes.clone())?.to_owned();
            return Some(Self {
                at: Pos::new(span.line, line.get(..span.bytes.start)?.chars().count()),
                template: PreferenceText::ReplaceOrigin,
                axes,
                draft: original.clone(),
                original,
            });
        }
        let (at, mut prefix, point) = position_insertion(source, map, point)?;
        prefix.push_str("prefer ");
        Some(Self {
            at,
            template: PreferenceText::Insert { prefix, point },
            axes,
            original: String::new(),
            draft: String::new(),
        })
    }

    fn rows(&self) -> usize {
        self.draft.bytes().filter(|&byte| byte == b'\n').count()
    }

    fn update(&mut self, position: Position, start: Position, digits: usize) -> Option<Change> {
        let text = if position == start {
            self.original.clone()
        } else {
            let [x, y] = [position.x, position.y];
            match &self.template {
                PreferenceText::Insert { prefix, point } => match self.axes {
                    [true, true] => format!(
                        "{prefix}{point} = ({}, {})",
                        number(x, digits),
                        number(y, digits)
                    ),
                    [true, false] => format!("{prefix}{point}.x = {}", number(x, digits)),
                    [false, true] => format!("{prefix}{point}.y = {}", number(y, digits)),
                    [false, false] => return None,
                },
                PreferenceText::ReplaceOrigin => format!(
                    "({}, {})",
                    number(if self.axes[0] { x } else { 0.0 }, digits),
                    number(if self.axes[1] { y } else { 0.0 }, digits)
                ),
            }
        };
        if text == self.draft {
            return None;
        }
        let end = self.draft.rsplit_once('\n').map_or_else(
            || Pos::new(self.at.line, self.at.col + self.draft.chars().count()),
            |(_, last)| Pos::new(self.at.line + self.rows(), last.chars().count()),
        );
        let change = Change::new(self.at, end, text.clone());
        self.draft = text;
        Some(change)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Precision {
    Pointer(usize),
    Grid(usize),
}

impl Precision {
    fn digits(self) -> usize {
        match self {
            Self::Pointer(digits) | Self::Grid(digits) => digits,
        }
    }
}

/// Provisional text for one gesture. The original editor keeps its undo history
/// until release, when the changed coordinates are committed together.
pub(super) struct PointDrag {
    pub id: u64,
    pub source_revision: u64,
    pub draft: EditorState,
    coordinates: Vec<Coordinate>,
    preference: Option<Preference>,
    start: Position,
    last_target: Option<Position>,
    precision: Precision,
}

impl PointDrag {
    pub fn new(
        id: u64,
        source: &EditorState,
        map: &SourceMap,
        point: usize,
        start: Position,
        precision: Precision,
    ) -> Option<Self> {
        let available = editable_axes(map, point);
        let placement = placement_axes(map, point);
        let prefer_axes = [0, 1].map(|axis| available[axis] && placement[axis]);
        let preference = prefer_axes
            .contains(&true)
            .then(|| Preference::new(source, map, point, prefer_axes))
            .flatten();
        let mut coordinates = [Axis::X, Axis::Y]
            .into_iter()
            .zip(targets(map, point))
            .zip(available)
            .filter_map(|((axis, targets), available)| {
                if !available {
                    return None;
                }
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
        if coordinates.is_empty() && preference.is_none() {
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
            preference,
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
            let added_rows = self.preference.as_ref().map_or(0, |preference| {
                if coordinate.start.line > preference.at.line {
                    preference.rows()
                } else {
                    0
                }
            });
            let start = Pos::new(
                coordinate.start.line + added_rows,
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
                _ => number(value, self.precision.digits()),
            };
            if text != coordinate.draft {
                changes.push(replace(start, &coordinate.draft, &text));
                coordinate.draft = text;
            }
        }
        if let Some(change) = self
            .preference
            .as_mut()
            .and_then(|preference| preference.update(position, self.start, self.precision.digits()))
        {
            changes.push(change);
        }
        if changes.is_empty() {
            return false;
        }
        changes.sort_unstable_by_key(|change| std::cmp::Reverse(change.from));
        self.draft
            .edit(None, changes, Why::Edit(EditKind::External), None, "canvas")
            .expect("a local edit without application hooks cannot be refused");
        true
    }

    pub fn finish(self, source: &EditorState) -> bool {
        if self.source_revision != source.version() {
            return false;
        }
        let mut changes: Vec<_> = self
            .coordinates
            .iter()
            .filter(|coordinate| coordinate.original != coordinate.draft)
            .map(|coordinate| replace(coordinate.start, &coordinate.original, &coordinate.draft))
            .collect();
        if let Some(preference) = self
            .preference
            .filter(|preference| preference.draft != preference.original)
        {
            changes.push(replace(
                preference.at,
                &preference.original,
                &preference.draft,
            ));
            changes.sort_unstable_by_key(|change| std::cmp::Reverse(change.from));
        }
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

    fn preview_map(text: &str) -> SourceMap {
        let (sketch, mut map) = geomera::parse_with_source_map(text).unwrap();
        let mut solver = geomera::PreviewSolver::default();
        assert!(solver.solve(sketch).status.is_feasible());
        solver.populate_source_mobility(&mut map);
        map
    }

    #[test]
    fn adds_a_preference_block_for_a_free_point_in_the_existing_indent() {
        let text = "sketch test\n  point A # retained\n  # trailing comment\n";
        let map = preview_map(text);
        let source = EditorState::new("test", text);
        let mut drag = PointDrag::new(
            1,
            &source,
            &map,
            0,
            Position { x: 0.0, y: 0.0 },
            Precision::Pointer(2),
        )
        .unwrap();
        assert!(drag.update(Position { x: 10.0, y: -5.0 }));
        let expected = "sketch test\n  point A # retained\n  constrain\n    prefer A = (10, -5)\n  # trailing comment\n";
        assert_eq!(drag.draft.text(), expected);
        assert!(drag.finish(&source));
        assert_eq!(source.text(), expected);
        source.undo(None, "test").unwrap().unwrap();
        assert_eq!(source.text(), text);
    }

    #[test]
    fn locking_a_placed_point_adds_one_hard_row_and_is_undoable() {
        let text =
            "sketch placed\n    point A\n    constrain\n        A.y = 4\n        prefer A.x = 10\n";
        let map = preview_map(text);
        assert!(can_lock(&map, 0));
        let source = EditorState::new("placed", text);
        assert!(lock_here(&source, &map, 0, Position { x: 10.0, y: 4.0 }));
        assert_eq!(
            source.text(),
            text.replace("    constrain\n", "    constrain\n        A.x = 10\n")
        );
        let solved = geomera::solve(&geomera::parse(&source.text()).unwrap());
        assert_eq!(solved.degrees_of_freedom, Some(0));
        source.undo(None, "test").unwrap().unwrap();
        assert_eq!(source.text(), text);
    }

    #[test]
    fn converts_a_unique_soft_origin_target_in_place() {
        let text = "sketch test\n    point A\n    constrain\n        prefer A = origin # keep\n";
        let map = preview_map(text);
        assert_eq!(editable_axes(&map, 0), [true, true]);
        let source = EditorState::new("test", text);
        let start = Position { x: 0.0, y: 0.0 };
        let mut drag = PointDrag::new(1, &source, &map, 0, start, Precision::Pointer(2)).unwrap();
        for (x, y) in [(5.0, 10.0), (-2.0, 30.0)] {
            assert!(drag.update(Position { x, y }));
            assert_eq!(
                drag.draft.text(),
                text.replace("origin", &format!("({x}, {y})"))
            );
        }
        assert!(drag.finish(&source));
        assert_eq!(source.text(), text.replace("origin", "(-2, 30)"));
    }

    #[test]
    fn can_move_the_unique_axis_of_a_soft_origin_target() {
        let text =
            "sketch test\n    point A\n    constrain\n        A.x = 3\n        prefer A = origin\n";
        let map = preview_map(text);
        assert_eq!(editable_axes(&map, 0), [false, true]);
        let source = EditorState::new("test", text);
        let mut drag = PointDrag::new(
            1,
            &source,
            &map,
            0,
            Position { x: 3.0, y: 0.0 },
            Precision::Pointer(2),
        )
        .unwrap();
        assert!(drag.update(Position { x: 3.0, y: 12.0 }));
        assert!(drag.finish(&source));
        assert_eq!(source.text(), text.replace("origin", "(0, 12)"));
    }

    #[test]
    fn cannot_insert_a_preference_at_the_constraint_limit() {
        let text = format!(
            "sketch test\n    point A, B\n    constrain\n{}",
            "        A = (0, 0)\n".repeat(192)
        );
        let map = preview_map(&text);
        assert_eq!(map.point_mobility(1), [true, true]);
        assert_eq!(editable_axes(&map, 1), [false, false]);
    }

    #[test]
    fn updates_a_literal_and_adds_a_preference_without_losing_draft_ranges() {
        let text = "sketch test\n  point A\n  constrain # reserved\n     A.x = 5 # retained\n";
        let map = preview_map(text);
        let source = EditorState::new("test", text);
        let start = Position { x: 5.0, y: 0.0 };
        let mut drag = PointDrag::new(1, &source, &map, 0, start, Precision::Pointer(2)).unwrap();
        for (x, y) in [(100.0, -5.0), (12.5, 30.0)] {
            assert!(drag.update(Position { x, y }));
            assert_eq!(
                drag.draft.text(),
                format!(
                    "sketch test\n  point A\n  constrain # reserved\n     prefer A.y = {y}\n     A.x = {x} # retained\n"
                )
            );
        }
        assert!(drag.update(start));
        assert_eq!(drag.draft.text(), text);
        assert!(!drag.finish(&source));
    }

    #[test]
    fn dragging_an_initialized_point_preserves_its_expression_and_comment() {
        let text = "sketch test\n    param width = 80 mm\n    construction point A = ((width / 2), -5) # leave the width alone\n";
        let map = preview_map(text);
        assert_eq!(editable_axes(&map, 0), [false, true]);
        let source = EditorState::new("test", text);
        let mut drag = PointDrag::new(
            1,
            &source,
            &map,
            0,
            Position { x: 40.0, y: -5.0 },
            Precision::Pointer(2),
        )
        .unwrap();
        assert!(drag.update(Position { x: 120.0, y: 7.0 }));
        assert!(drag.finish(&source));
        assert_eq!(source.text(), text.replace("-5)", "7)"));
        let report = geomera::solve(&geomera::parse(&source.text()).unwrap());
        assert_eq!(
            report.geometry.unwrap().points[0].position,
            Position { x: 40.0, y: 7.0 }
        );
    }

    #[test]
    fn an_ambiguous_axis_leaves_the_unique_axis_editable() {
        let text = "sketch example\n    point A\n    constrain\n        A.x = 2\n        prefer A.x = 3\n        prefer A.y = 5 # keep\n";
        let (_, map) = geomera::parse_with_source_map(text).unwrap();
        assert_eq!(editable_axes(&map, 0), [false, true]);
        let source = EditorState::new("test", text);
        let mut drag = PointDrag::new(
            1,
            &source,
            &map,
            0,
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
            &map,
            0,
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
