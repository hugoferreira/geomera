use egui_pop_editors::EditorState;
use egui_pop_editors::buffer::{Pos, byte_at};
use egui_pop_editors::selection::Selection;
use geomera::{
    ConstraintSource, DimensionId, DimensionSource, Geometry, SolveReport, SourceEntity, SourceMap,
    SourceSpan,
};
use smallvec::SmallVec;

/// Match an explicitly selected solution after a solve can reorder branches.
pub(super) fn continued_branch(
    previous: &Geometry,
    report: &SolveReport,
    fallback: usize,
) -> usize {
    let Some(primary) = &report.geometry else {
        return 0;
    };
    let points = matched_entities(&previous.points, &primary.points, |point| &point.name);
    let circles = matched_entities(&previous.circles, &primary.circles, |circle| &circle.name);
    let arcs = matched_entities(&previous.arcs, &primary.arcs, |arc| &arc.name);
    let curves = matched_entities(&previous.curves, &primary.curves, |curve| &curve.name);
    if points.is_empty() && circles.is_empty() && arcs.is_empty() && curves.is_empty() {
        return fallback.min(report.alternatives.len());
    }
    std::iter::once(primary)
        .chain(&report.alternatives)
        .enumerate()
        .map(|(index, geometry)| {
            let mut same = 0;
            let mut distance = 0.0;
            let mut measure = |before: f64, after: f64| {
                same += usize::from(before == after);
                distance += ((before - after) / before.abs().max(after.abs()).max(1.0)).powi(2);
            };
            for &(old, new) in &points {
                let a = previous.points[old].position;
                let b = geometry.points[new].position;
                measure(a.x, b.x);
                measure(a.y, b.y);
            }
            for &(old, new) in &circles {
                let a = &previous.circles[old];
                let b = &geometry.circles[new];
                measure(a.center.x, b.center.x);
                measure(a.center.y, b.center.y);
                measure(a.radius, b.radius);
            }
            for &(old, new) in &arcs {
                measure(previous.arcs[old].sweep, geometry.arcs[new].sweep);
            }
            for &(old, new) in &curves {
                for fraction in [0.25, 0.5, 0.75] {
                    let a = previous.curves[old].point_at(fraction);
                    let b = geometry.curves[new].point_at(fraction);
                    measure(a.x, b.x);
                    measure(a.y, b.y);
                }
            }
            (index, same, distance)
        })
        .min_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.2.total_cmp(&b.2))
                .then_with(|| (a.0 != fallback).cmp(&(b.0 != fallback)))
        })
        .map_or(0, |(index, _, _)| index)
}

fn matched_entities<T>(
    previous: &[T],
    current: &[T],
    name: impl Fn(&T) -> &str,
) -> Vec<(usize, usize)> {
    previous
        .iter()
        .enumerate()
        .filter_map(|(old, entity)| {
            current
                .iter()
                .position(|other| name(other) == name(entity))
                .map(|new| (old, new))
        })
        .collect()
}

#[derive(Default)]
pub(super) struct CanvasSelection<'a> {
    pub entity: Option<SourceEntity>,
    pub dimensions: SmallVec<[&'a DimensionSource; 2]>,
    pub constraint: Option<&'a ConstraintSource>,
}

impl<'a> CanvasSelection<'a> {
    pub fn from_source(source: &EditorState, map: &'a SourceMap) -> Self {
        let span = source.selection().span();
        if span.start.line != span.end.line {
            return Self::default();
        }
        let row = span.start.line;
        let line = source.lines(row, row + 1);
        let start = byte_at(&line, span.start.col);
        let end = byte_at(&line, span.end.col);
        let mut dimensions: SmallVec<_> = map.dimensions_at(row, start..end).collect();
        let mut constraint = None;
        if dimensions.is_empty() {
            constraint = map.constraint_at(row, start..end);
        }
        let entity = selected_entity(map, row, start, end, span.is_empty());
        if let Some(dimension) =
            entity.and_then(|entity| map.dimension(DimensionId::Automatic(entity)))
        {
            dimensions.push(dimension);
        }
        Self {
            entity,
            dimensions,
            constraint,
        }
    }
}

fn selected_entity(
    map: &SourceMap,
    row: usize,
    start: usize,
    end: usize,
    caret: bool,
) -> Option<SourceEntity> {
    let entity = map.entity_at(row, start);
    if caret {
        // Clicking the right half of a name places the caret just after it.
        return entity.or_else(|| map.entity_at(row, start.checked_sub(1)?));
    }
    let entity = entity?;
    (map.entity_at(row, end.checked_sub(1)?) == Some(entity)).then_some(entity)
}

pub(super) fn reveal(source: &EditorState, span: &SourceSpan) {
    let line = source.lines(span.line, span.line + 1);
    if let (Some(start), Some(end)) = (line.get(..span.bytes.start), line.get(..span.bytes.end)) {
        source.set_selection(Selection::new(
            Pos::new(span.line, start.chars().count()),
            Pos::new(span.line, end.chars().count()),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constraint_selection_prioritizes_dimension_values_and_preserves_typed_operands() {
        let source = geomera::BRACKET.replace("parallel AB CD", "prefer parallel AB CD # align λ");
        let (_, map) = geomera::parse_with_source_map(&source).unwrap();
        let state = EditorState::new("constraint-selection", &source);
        let select = |text: &str| {
            let (line, line_text) = source
                .lines()
                .enumerate()
                .find(|(_, line)| line.contains(text))
                .unwrap();
            let col = line_text[..line_text.find(text).unwrap_or_default()]
                .chars()
                .count();
            state.set_selection(Selection::caret(Pos::new(line, col)));
            CanvasSelection::from_source(&state, &map)
        };

        let parallel = select("parallel AB CD").constraint.unwrap();
        assert!(parallel.soft);
        assert_eq!(parallel.kind, geomera::ConstraintKind::Parallel);
        assert_eq!(
            parallel.entities,
            [SourceEntity::Line(0), SourceEntity::Line(2)]
        );
        let row =
            &source.lines().nth(parallel.statement.line).unwrap()[parallel.statement.bytes.clone()];
        assert_eq!(row, "prefer parallel AB CD");
        assert!(select("align λ").constraint.is_none());

        let length = select("length AB");
        assert_eq!(
            length.constraint.unwrap().kind,
            geomera::ConstraintKind::Length
        );
        assert!(length.dimensions.is_empty());
        let value = select("80");
        assert!(value.constraint.is_none());
        assert_eq!(
            value.dimensions[0].id,
            DimensionId::Automatic(SourceEntity::Line(0))
        );
    }

    #[test]
    fn editor_positions_preserve_source_identity_past_a_unicode_comment() {
        let source = "# café λ\nsketch sketch\n    point A, B, C\n    line AB = A -- B\n";
        let (_, map) = geomera::parse_with_source_map(source).unwrap();
        let state = EditorState::new("test-source", source);
        let b = SourceEntity::Point(1);

        reveal(&state, map.declaration(b).unwrap());
        assert_eq!(state.selected_text(), "B");
        assert_eq!(CanvasSelection::from_source(&state, &map).entity, Some(b));

        let declaration = map.declaration(b).unwrap();
        state.set_selection(Selection::caret(Pos::new(
            declaration.line,
            declaration.bytes.end,
        )));
        assert_eq!(CanvasSelection::from_source(&state, &map).entity, Some(b));
        state.set_selection(Selection::caret(Pos::new(
            declaration.line,
            declaration.bytes.end + 1,
        )));
        assert_eq!(CanvasSelection::from_source(&state, &map).entity, None);

        let reference = source.lines().nth(3).unwrap().rfind('B').unwrap();
        state.set_selection(Selection::caret(Pos::new(3, reference)));
        assert_eq!(CanvasSelection::from_source(&state, &map).entity, Some(b));

        state.set_selection(Selection::caret(Pos::new(0, 7)));
        assert_eq!(CanvasSelection::from_source(&state, &map).entity, None);
    }
}
