//! Source identities for consumers that present a sketch beside its solved geometry.

use std::ops::Range;

/// An entity's index in the corresponding array of the sketch and solved geometry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceEntity {
    Point(usize),
    Line(usize),
    Circle(usize),
    Arc(usize),
}

/// A single-line span in the parsed source, with a zero-based line and byte columns.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceSpan {
    pub line: usize,
    pub bytes: Range<usize>,
}

/// Links from source declarations and their entity references to the validated sketch.
#[derive(Debug, Default)]
pub struct SourceMap {
    declarations: Vec<(SourceEntity, SourceSpan)>,
    references: Vec<(SourceEntity, SourceSpan)>,
}

impl SourceMap {
    /// Find the entity declared or referenced at the given source byte position.
    pub fn entity_at(&self, line: usize, byte: usize) -> Option<SourceEntity> {
        self.declarations
            .iter()
            .chain(&self.references)
            .find(|(_, span)| span.line == line && span.bytes.contains(&byte))
            .map(|&(entity, _)| entity)
    }

    /// Find the name in an entity's declaration.
    pub fn declaration(&self, entity: SourceEntity) -> Option<&SourceSpan> {
        self.declarations
            .iter()
            .find(|&&(candidate, _)| candidate == entity)
            .map(|(_, span)| span)
    }

    pub(crate) fn declare(&mut self, entity: SourceEntity, span: SourceSpan) {
        self.declarations.push((entity, span));
    }

    pub(crate) fn reference(&mut self, entity: SourceEntity, span: SourceSpan) {
        self.references.push((entity, span));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_with_source_map;

    #[test]
    fn resolves_declarations_and_forward_references_to_exact_name_spans() {
        let source = "# contrôle λ\r\nsketch refs\r\n    construction arc arc = start---end around O # end\r\n    line CD = end--start\r\n    point start, end, O\r\n    circle H\r\n";
        let (_, map) = parse_with_source_map(source).unwrap();
        for (entity, name) in [
            (SourceEntity::Arc(0), "arc"),
            (SourceEntity::Line(0), "CD"),
            (SourceEntity::Point(0), "start"),
            (SourceEntity::Point(1), "end"),
            (SourceEntity::Point(2), "O"),
            (SourceEntity::Circle(0), "H"),
        ] {
            let span = map.declaration(entity).unwrap();
            let line = source.lines().nth(span.line).unwrap();
            assert_eq!(&line[span.bytes.clone()], name);
            assert_eq!(map.entity_at(span.line, span.bytes.start), Some(entity));
            assert_eq!(map.entity_at(span.line, span.bytes.end), None);
        }
        for (line, name, entity) in [
            (2, "start", SourceEntity::Point(0)),
            (2, "end", SourceEntity::Point(1)),
            (2, "O", SourceEntity::Point(2)),
            (3, "end", SourceEntity::Point(1)),
            (3, "start", SourceEntity::Point(0)),
        ] {
            let text = source.lines().nth(line).unwrap();
            assert_eq!(map.entity_at(line, text.find(name).unwrap()), Some(entity));
        }
        let arc_line = source.lines().nth(2).unwrap();
        assert_eq!(map.entity_at(2, arc_line.find("arc").unwrap()), None);
        assert_eq!(map.entity_at(2, arc_line.rfind("end").unwrap()), None);
    }
}
