use egui_pop_editors::EditorState;
use egui_pop_editors::buffer::{Pos, byte_at};
use egui_pop_editors::selection::Selection;
use geomera::{
    ConstraintSource, DimensionId, DimensionSource, SourceEntity, SourceMap, SourceSpan,
};

#[derive(Default)]
pub(super) struct CanvasSelection<'a> {
    pub entity: Option<SourceEntity>,
    pub dimensions: Vec<&'a DimensionSource>,
    pub constraint: Option<&'a ConstraintSource>,
}

impl<'a> CanvasSelection<'a> {
    pub fn from_source(source: &EditorState, map: &'a SourceMap) -> Self {
        let span = source.selection().span();
        let mut dimensions = Vec::new();
        let mut constraint = None;
        if span.start.line == span.end.line {
            let line = source.lines(span.start.line, span.start.line + 1);
            let start = byte_at(&line, span.start.col);
            let end = byte_at(&line, span.end.col);
            dimensions.extend(map.dimensions_at(span.start.line, start..end));
            if dimensions.is_empty() {
                constraint = map.constraint_at(span.start.line, start..end);
            }
        }
        let entity = selected_entity(source, map);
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

pub(super) fn selected_entity(source: &EditorState, map: &SourceMap) -> Option<SourceEntity> {
    let span = source.selection().span();
    if span.start.line != span.end.line {
        return None;
    }
    let line = source.lines(span.start.line, span.start.line + 1);
    let start = byte_at(&line, span.start.col);
    let entity = map.entity_at(span.start.line, start);
    if span.is_empty() {
        // Clicking the right half of a name places the caret just after it.
        return entity.or_else(|| map.entity_at(span.start.line, start.checked_sub(1)?));
    }
    let entity = entity?;
    let end = byte_at(&line, span.end.col);
    (map.entity_at(span.end.line, end.checked_sub(1)?) == Some(entity)).then_some(entity)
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
        assert_eq!(selected_entity(&state, &map), Some(b));

        let declaration = map.declaration(b).unwrap();
        state.set_selection(Selection::caret(Pos::new(
            declaration.line,
            declaration.bytes.end,
        )));
        assert_eq!(selected_entity(&state, &map), Some(b));
        state.set_selection(Selection::caret(Pos::new(
            declaration.line,
            declaration.bytes.end + 1,
        )));
        assert_eq!(selected_entity(&state, &map), None);

        let reference = source.lines().nth(3).unwrap().rfind('B').unwrap();
        state.set_selection(Selection::caret(Pos::new(3, reference)));
        assert_eq!(selected_entity(&state, &map), Some(b));

        state.set_selection(Selection::caret(Pos::new(0, 7)));
        assert_eq!(selected_entity(&state, &map), None);
    }
}
